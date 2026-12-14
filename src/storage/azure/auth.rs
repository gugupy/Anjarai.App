//! "Sign in with Microsoft": OAuth 2.0 authorization code flow with PKCE and a
//! loopback redirect, the flow Microsoft recommends for desktop apps. No client
//! secret is involved; the browser does the sign-in, and the app receives a
//! one-time code on `http://localhost:<port>` and trades it for tokens.
//!
//! Afterwards [`Tokens`] keeps one refresh token (in the Keychain) and turns it
//! into short-lived access tokens per tenant and API, in memory only.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, anyhow, bail};
use base64::prelude::*;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use uuid::Uuid;

use crate::brand;
use crate::storage::secrets;

const LOGIN: &str = "https://login.microsoftonline.com";
/// Where sign-in starts when no directory is given: work and school accounts.
/// A personal Microsoft account can't use this entrance (Microsoft sends it
/// back to "Pick an account"); it signs in to its Azure directory instead.
const WORK_ACCOUNTS: &str = "organizations";
/// The tenant id Microsoft gives personal accounts outside any directory.
const PERSONAL_ACCOUNTS_TENANT: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
/// Azure Resource Manager: list tenants, subscriptions, accounts, containers.
pub const ARM_SCOPE: &str = "https://management.azure.com/user_impersonation";
/// Azure Storage data plane: read and write blobs as the signed-in user.
pub const STORAGE_SCOPE: &str = "https://storage.azure.com/user_impersonation";
/// The keychain field holding the refresh token.
pub const REFRESH_TOKEN: &str = "refresh_token";
/// How long to wait for the user to finish signing in in the browser.
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(5 * 60);

/// The app's Entra client ID, if one is configured.
pub fn client_id() -> Option<String> {
    std::env::var("ANJARAI_AZURE_CLIENT_ID")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .or_else(|| Some(brand::AZURE_CLIENT_ID.to_string()).filter(|v| !v.is_empty()))
}

pub fn http() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(concat!("Anjarai/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("HTTP client")
}

/// Result of a successful sign-in.
#[derive(Debug, Clone)]
pub struct SignedIn {
    /// e.g. `you@contoso.com`, for display.
    pub username: String,
    /// The tenant the user signed in to (their home directory).
    pub home_tenant: String,
    pub refresh_token: String,
}

/// A sign-in waiting for the browser. Create it on any thread, open
/// [`PendingSignIn::url`] in the browser, then await [`PendingSignIn::finish`]
/// on the Tokio runtime.
pub struct PendingSignIn {
    pub url: String,
    /// `organizations`, or the directory the user named.
    authority: String,
    listener: std::net::TcpListener,
    redirect_uri: String,
    client_id: String,
    verifier: String,
    state: String,
}

/// Start signing in. `directory` is the Azure directory (tenant) to sign in
/// to, as a domain (`contoso.onmicrosoft.com`) or tenant id; required for
/// personal Microsoft accounts, optional for work and school accounts.
pub fn start_sign_in(directory: Option<&str>) -> Result<PendingSignIn> {
    let authority = match directory.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => check_directory(d)?,
        None => WORK_ACCOUNTS.to_string(),
    };
    let client_id = client_id().ok_or_else(|| {
        anyhow!(
            "Sign in with Microsoft isn't set up in this build: it needs an app \
             registration client ID (brand::AZURE_CLIENT_ID or ANJARAI_AZURE_CLIENT_ID)"
        )
    })?;
    // Port 0: the OS picks a free port. Entra accepts any port on
    // `http://localhost` for desktop (public client) apps.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").context("starting sign-in")?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://localhost:{port}");
    let verifier = random_string(32);
    let state = random_string(16);
    let url = reqwest::Url::parse_with_params(
        &format!("{LOGIN}/{authority}/oauth2/v2.0/authorize"),
        [
            ("client_id", client_id.as_str()),
            ("response_type", "code"),
            ("redirect_uri", &redirect_uri),
            ("response_mode", "query"),
            // Ask consent for storage too, so reading files later doesn't
            // need a second consent prompt. (The token exchange below names
            // one API at a time, as Microsoft requires.)
            ("scope", &format!("{} {STORAGE_SCOPE}", sign_in_scopes())),
            ("state", &state),
            ("code_challenge", &pkce_challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("prompt", "select_account"),
        ],
    )?
    .to_string();
    Ok(PendingSignIn {
        url,
        authority,
        listener,
        redirect_uri,
        client_id,
        verifier,
        state,
    })
}

/// A directory as a domain or tenant id; it goes into the sign-in URL path.
fn check_directory(directory: &str) -> Result<String> {
    let ok = directory.len() <= 253
        && directory
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    if !ok {
        bail!(
            "“{directory}” isn't a directory. Use a domain like contoso.onmicrosoft.com \
             or a tenant ID"
        );
    }
    Ok(directory.to_ascii_lowercase())
}

fn sign_in_scopes() -> String {
    format!("{ARM_SCOPE} offline_access openid profile")
}

impl PendingSignIn {
    /// Wait for the browser to come back, then exchange the code for tokens.
    pub async fn finish(self, http: reqwest::Client) -> Result<SignedIn> {
        let listener = tokio::net::TcpListener::from_std(self.listener)?;
        let code = tokio::time::timeout(SIGN_IN_TIMEOUT, receive_code(&listener, &self.state))
            .await
            .map_err(|_| anyhow!("Sign-in timed out. Try again."))??;
        let token: TokenResponse = post_token(
            &http,
            &self.authority,
            &[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", &self.redirect_uri),
                ("code_verifier", &self.verifier),
                ("scope", &sign_in_scopes()),
            ],
        )
        .await?;
        let claims = token
            .id_token
            .as_deref()
            .map(id_token_claims)
            .transpose()?
            .ok_or_else(|| anyhow!("Microsoft didn't return an ID token"))?;
        if claims.tid == PERSONAL_ACCOUNTS_TENANT {
            bail!(
                "That's a personal Microsoft account. Enter your Azure directory \
                 (for example yournamegmail.onmicrosoft.com) and sign in again."
            );
        }
        let refresh_token = token
            .refresh_token
            .ok_or_else(|| anyhow!("Microsoft didn't return a refresh token"))?;
        Ok(SignedIn {
            username: claims
                .preferred_username
                .or(claims.email)
                .or(claims.name)
                .unwrap_or_else(|| "Microsoft account".into()),
            home_tenant: claims.tid,
            refresh_token,
        })
    }
}

/// Accept connections until one carries the redirect (`?code=…&state=…` or
/// `?error=…`). Browsers may also ask for `/favicon.ico`; those get a 404.
async fn receive_code(listener: &tokio::net::TcpListener, state: &str) -> Result<String> {
    loop {
        let (mut stream, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let mut len = 0;
        while len < buf.len() {
            let n = stream.read(&mut buf[len..]).await?;
            if n == 0 {
                break;
            }
            len += n;
            if buf[..len].windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
        }
        let request = String::from_utf8_lossy(&buf[..len]);
        let Some(callback) = parse_callback(&request) else {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await;
            continue;
        };
        let (title, message, result) = match callback {
            Callback::Code { code, state: s } if s == state => (
                "Signed in",
                "You're signed in to Anjarai. You can close this tab and go back to the app.",
                Ok(code),
            ),
            Callback::Code { .. } => (
                "Sign-in failed",
                "This sign-in doesn't match the one Anjarai started. Try again from the app.",
                Err(anyhow!("Sign-in response didn't match (state mismatch)")),
            ),
            Callback::Error { error, description } => (
                "Sign-in failed",
                "Microsoft didn't complete the sign-in. Go back to Anjarai for details.",
                Err(anyhow!(
                    "{}",
                    description.unwrap_or_else(|| format!("Sign-in failed: {error}"))
                )),
            ),
        };
        let body = callback_page(title, message);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        return result;
    }
}

#[derive(Debug, PartialEq)]
enum Callback {
    Code {
        code: String,
        state: String,
    },
    Error {
        error: String,
        description: Option<String>,
    },
}

/// Parse `GET /?code=…&state=… HTTP/1.1` (or `?error=…`). `None` for any
/// other request.
fn parse_callback(request: &str) -> Option<Callback> {
    let target = request.lines().next()?.strip_prefix("GET ")?;
    let target = target.split(' ').next()?;
    let url = reqwest::Url::parse(&format!("http://localhost{target}")).ok()?;
    if url.path() != "/" {
        return None;
    }
    let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
    if let Some(error) = params.get("error") {
        return Some(Callback::Error {
            error: error.clone(),
            description: params.get("error_description").cloned(),
        });
    }
    Some(Callback::Code {
        code: params.get("code")?.clone(),
        state: params.get("state").cloned().unwrap_or_default(),
    })
}

fn callback_page(title: &str, message: &str) -> String {
    format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>{title} · Anjarai</title>\
         <style>body{{font:15px -apple-system,system-ui,sans-serif;display:grid;place-items:center;\
         height:90vh;margin:0;color:#1b1435;background:#f8f6fc}}@media(prefers-color-scheme:dark)\
         {{body{{color:#ebe5f3;background:#0f0c1c}}}}main{{text-align:center;max-width:28rem}}\
         h1{{font-weight:500;font-size:1.4rem}}</style></head><body><main><h1>{title}</h1>\
         <p>{message}</p></main></body></html>"
    )
}

fn random_string(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("system random number generator");
    BASE64_URL_SAFE_NO_PAD.encode(buf)
}

/// PKCE S256: base64url(sha256(verifier)).
fn pkce_challenge(verifier: &str) -> String {
    BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Deserialize)]
struct IdClaims {
    tid: String,
    preferred_username: Option<String>,
    email: Option<String>,
    name: Option<String>,
}

/// Read the claims of an ID token. It came straight from Microsoft over TLS in
/// the token response, so it is only decoded here, not verified.
fn id_token_claims(id_token: &str) -> Result<IdClaims> {
    let payload = id_token
        .split('.')
        .nth(1)
        .ok_or_else(|| anyhow!("malformed ID token"))?;
    let json = BASE64_URL_SAFE_NO_PAD
        .decode(payload.trim_end_matches('='))
        .context("decoding ID token")?;
    Ok(serde_json::from_slice(&json)?)
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: u64,
    refresh_token: Option<String>,
    id_token: Option<String>,
}

#[derive(Deserialize)]
struct TokenError {
    error: String,
    error_description: Option<String>,
}

async fn post_token(
    http: &reqwest::Client,
    tenant: &str,
    form: &[(&str, &str)],
) -> Result<TokenResponse> {
    let response = http
        .post(format!("{LOGIN}/{tenant}/oauth2/v2.0/token"))
        .form(form)
        .send()
        .await
        .context("contacting Microsoft sign-in")?;
    if response.status().is_success() {
        return Ok(response.json().await?);
    }
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    match serde_json::from_str::<TokenError>(&body) {
        Ok(e) if matches!(e.error.as_str(), "invalid_grant" | "interaction_required") => {
            Err(anyhow!(SignInAgain(
                first_line(e.error_description.as_deref().unwrap_or(&e.error)).to_string()
            )))
        }
        Ok(e) => bail!(
            "{}",
            first_line(e.error_description.as_deref().unwrap_or(&e.error))
        ),
        Err(_) => bail!("Microsoft sign-in returned {status}"),
    }
}

/// Entra error descriptions carry trace and correlation ids on later lines.
fn first_line(s: &str) -> &str {
    s.lines().next().unwrap_or(s).trim()
}

/// The saved sign-in no longer works (expired, revoked, password changed, or
/// a tenant needs MFA): the user has to sign in again.
#[derive(Debug)]
pub struct SignInAgain(pub String);

impl std::fmt::Display for SignInAgain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Sign in again to continue: {}", self.0)
    }
}

impl std::error::Error for SignInAgain {}

#[derive(Clone)]
pub struct AccessToken {
    pub token: String,
    pub expires_at: SystemTime,
}

/// Access tokens for one signed-in account, made from its refresh token.
pub struct Tokens {
    connection: Uuid,
    client_id: String,
    http: reqwest::Client,
    /// Refresh token (rotated by Microsoft on use) and cached access tokens by
    /// (tenant, scope). One lock, so two refreshes never race the rotation.
    state: tokio::sync::Mutex<TokenState>,
}

struct TokenState {
    refresh_token: String,
    access: HashMap<(String, &'static str), AccessToken>,
}

impl Tokens {
    /// Load the refresh token saved for `connection` from the keychain.
    pub fn load(connection: Uuid, http: reqwest::Client) -> Result<Self> {
        let client_id = client_id()
            .ok_or_else(|| anyhow!("Sign in with Microsoft isn't set up in this build"))?;
        let refresh_token = secrets::get(connection, REFRESH_TOKEN)?
            .ok_or_else(|| anyhow!(SignInAgain("no saved sign-in".into())))?;
        Ok(Self {
            connection,
            client_id,
            http,
            state: tokio::sync::Mutex::new(TokenState {
                refresh_token,
                access: HashMap::new(),
            }),
        })
    }

    /// An access token for `scope` in `tenant`, from the cache or refreshed.
    pub async fn get(&self, tenant: &str, scope: &'static str) -> Result<AccessToken> {
        let mut state = self.state.lock().await;
        let key = (tenant.to_string(), scope);
        if let Some(t) = state.access.get(&key)
            && t.expires_at > SystemTime::now() + Duration::from_secs(120)
        {
            return Ok(t.clone());
        }
        let scopes = format!("{scope} offline_access");
        let refresh_token = state.refresh_token.clone();
        let response = post_token(
            &self.http,
            tenant,
            &[
                ("client_id", self.client_id.as_str()),
                ("grant_type", "refresh_token"),
                ("refresh_token", &refresh_token),
                ("scope", &scopes),
            ],
        )
        .await?;
        if let Some(new) = response.refresh_token
            && new != state.refresh_token
        {
            // Keep the newest one; older ones stop working eventually.
            secrets::set(self.connection, REFRESH_TOKEN, &new)?;
            state.refresh_token = new;
        }
        let token = AccessToken {
            token: response.access_token,
            expires_at: SystemTime::now() + Duration::from_secs(response.expires_in),
        };
        state.access.insert(key, token.clone());
        Ok(token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_matches_rfc7636_example() {
        // RFC 7636, appendix B.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn callback_parsing() {
        assert_eq!(
            parse_callback("GET /?code=abc%2F1&state=xyz HTTP/1.1\r\nHost: localhost\r\n\r\n"),
            Some(Callback::Code {
                code: "abc/1".into(),
                state: "xyz".into()
            })
        );
        assert_eq!(
            parse_callback(
                "GET /?error=access_denied&error_description=User+cancelled HTTP/1.1\r\n"
            ),
            Some(Callback::Error {
                error: "access_denied".into(),
                description: Some("User cancelled".into())
            })
        );
        assert_eq!(parse_callback("GET /favicon.ico HTTP/1.1\r\n"), None);
        assert_eq!(parse_callback("POST /?code=a HTTP/1.1\r\n"), None);
        assert_eq!(parse_callback("GET /?foo=bar HTTP/1.1\r\n"), None);
    }

    #[test]
    fn id_token_claims_are_read() {
        let payload = BASE64_URL_SAFE_NO_PAD
            .encode(r#"{"tid":"t-1","preferred_username":"me@contoso.com","name":"Me"}"#);
        let claims = id_token_claims(&format!("h.{payload}.s")).unwrap();
        assert_eq!(claims.tid, "t-1");
        assert_eq!(claims.preferred_username.as_deref(), Some("me@contoso.com"));
    }

    /// The loopback listener: a favicon request is ignored, a wrong state is
    /// refused, and the browser gets a page back in each case.
    #[tokio::test]
    async fn loopback_receives_code() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let browser = |request: &'static str| async move {
            let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
            s.write_all(request.as_bytes()).await.unwrap();
            let mut response = String::new();
            s.read_to_string(&mut response).await.unwrap();
            response
        };
        let server = tokio::spawn(async move { receive_code(&listener, "s1").await });
        assert!(
            browser("GET /favicon.ico HTTP/1.1\r\n\r\n")
                .await
                .starts_with("HTTP/1.1 404")
        );
        let page = browser("GET /?code=the-code&state=s1 HTTP/1.1\r\n\r\n").await;
        assert!(page.contains("You're signed in"));
        assert_eq!(server.await.unwrap().unwrap(), "the-code");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { receive_code(&listener, "s1").await });
        let mut s = tokio::net::TcpStream::connect(addr).await.unwrap();
        s.write_all(b"GET /?code=x&state=forged HTTP/1.1\r\n\r\n")
            .await
            .unwrap();
        assert!(server.await.unwrap().is_err());
    }

    #[test]
    fn directories_are_checked() {
        assert_eq!(
            check_directory("Contoso.onmicrosoft.com").unwrap(),
            "contoso.onmicrosoft.com"
        );
        assert!(check_directory("72f988bf-86f1-41af-91ab-2d7cd011db47").is_ok());
        assert!(check_directory("evil/../x").is_err());
        assert!(check_directory("a?b").is_err());
    }

    #[test]
    fn random_strings_differ() {
        let (a, b) = (random_string(32), random_string(32));
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
    }
}
