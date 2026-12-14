//! One signed-in Microsoft account, browsed as a tree:
//!
//! ```text
//! ""                              subscriptions (all tenants)
//! "{sub}/"                        storage accounts
//! "{sub}/{account}/"              containers
//! "{sub}/{account}/{container}/…" blobs, through an OpenDAL operator
//! ```
//!
//! The first three levels come from Azure Resource Manager and are read-only;
//! below them every operation goes to an `Azblob` operator for that container,
//! signed with the user's own token (or the account key, if they chose that).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Result, anyhow, bail};
use opendal::Operator;
use opendal::reqsign_core::time::Timestamp;
use opendal::reqsign_core::{Context, ProvideCredential};
use opendal::services::Azblob;
use opendal::services::reqsign_azure_storage::Credential;
use uuid::Uuid;

use super::arm::{self, StorageAccount, Subscription};
use super::auth::{ARM_SCOPE, STORAGE_SCOPE, Tokens};
use crate::storage::ops::{self, Details, Item};

/// Where a path points in the tree.
#[derive(Debug, PartialEq, Eq)]
pub enum At<'a> {
    Root,
    Subscription(&'a str),
    Account(&'a str, &'a str),
    /// Inside a container; `path` is relative to it (`""` = its root).
    Blob {
        sub: &'a str,
        account: &'a str,
        container: &'a str,
        path: &'a str,
    },
}

impl<'a> At<'a> {
    pub fn parse(path: &'a str) -> Self {
        let path = path.trim_start_matches('/');
        let mut parts = path.splitn(4, '/');
        let mut next = || parts.next().filter(|s| !s.is_empty());
        match (next(), next(), next()) {
            (None, ..) => At::Root,
            (Some(sub), None, _) => At::Subscription(sub),
            (Some(sub), Some(account), None) => At::Account(sub, account),
            (Some(sub), Some(account), Some(container)) => At::Blob {
                sub,
                account,
                container,
                path: path.splitn(4, '/').nth(3).unwrap_or_default(),
            },
        }
    }

    /// Only container contents can change; the levels above are Azure resources.
    pub fn writable(&self) -> bool {
        matches!(self, At::Blob { .. })
    }
}

pub struct AzureSession {
    home_tenant: String,
    tokens: Arc<Tokens>,
    http: reqwest::Client,
    /// Filled in by listings; used for names and to know each one's tenant.
    subscriptions: Mutex<HashMap<String, Subscription>>,
    accounts: Mutex<HashMap<(String, String), StorageAccount>>,
    operators: Mutex<HashMap<(String, String, String), Operator>>,
    /// Accounts the user switched to key access: (sub, account) -> key.
    keys: Mutex<HashMap<(String, String), String>>,
}

impl AzureSession {
    pub fn open(connection: Uuid, home_tenant: &str) -> Result<Self> {
        let http = super::auth::http();
        Ok(Self {
            home_tenant: home_tenant.to_string(),
            tokens: Arc::new(Tokens::load(connection, http.clone())?),
            http,
            subscriptions: Mutex::default(),
            accounts: Mutex::default(),
            operators: Mutex::default(),
            keys: Mutex::default(),
        })
    }

    /// Display name for the folder at `path` (a subscription's name instead of
    /// its id); other levels are shown as they are.
    pub fn label(&self, path: &str) -> Option<String> {
        match At::parse(path) {
            At::Subscription(sub) => self
                .subscriptions
                .lock()
                .unwrap()
                .get(sub)
                .map(|s| s.display_name.clone()),
            _ => None,
        }
    }

    pub async fn list(&self, dir: &str) -> Result<Vec<Item>> {
        let virtual_dir = |path: String, name: String, kind: &'static str| Item {
            path,
            name,
            is_dir: true,
            size: None,
            modified: None,
            kind: Some(kind),
        };
        let mut items: Vec<Item> = match At::parse(dir) {
            At::Root => self
                .load_subscriptions()
                .await?
                .into_iter()
                .map(|s| {
                    virtual_dir(
                        format!("{}/", s.subscription_id),
                        s.display_name,
                        "Subscription",
                    )
                })
                .collect(),
            At::Subscription(sub) => self
                .load_accounts(sub)
                .await?
                .into_iter()
                .map(|a| virtual_dir(format!("{sub}/{}/", a.name), a.name, "Storage account"))
                .collect(),
            At::Account(sub, account) => {
                let account = self.account(sub, account).await?;
                let token = self.arm_token(sub).await?;
                arm::containers(&self.http, &token, &account)
                    .await?
                    .into_iter()
                    .map(|c| {
                        virtual_dir(
                            format!("{sub}/{}/{}/", account.name, c.name),
                            c.name,
                            "Container",
                        )
                    })
                    .collect()
            }
            At::Blob {
                sub,
                account,
                container,
                path,
            } => {
                let op = self.operator(sub, account, container).await?;
                let prefix = format!("{sub}/{account}/{container}/");
                let mut items = ops::list(&op, path).await.map_err(explain_denied)?;
                for item in &mut items {
                    item.path.insert_str(0, &prefix);
                }
                return Ok(items);
            }
        };
        items.sort_by_key(|i| i.name.to_lowercase());
        Ok(items)
    }

    pub async fn stat(&self, path: &str) -> Result<Details> {
        let (op, prefix, rest) = self.blob(path).await?;
        let Some((op, rest)) = op.zip(rest) else {
            return Ok(Details {
                path: path.to_string(),
                is_dir: true,
                ..Default::default()
            });
        };
        let mut details = ops::stat(&op, rest).await.map_err(explain_denied)?;
        details.path.insert_str(0, &prefix);
        Ok(details)
    }

    /// The operator and in-container path for a blob path; `None` for the
    /// read-only levels above containers.
    pub async fn blob_operator<'a>(&self, path: &'a str) -> Result<(Operator, &'a str)> {
        match self.blob(path).await? {
            (Some(op), _, Some(rest)) => Ok((op, rest)),
            _ => bail!("Not available here: choose a container first"),
        }
    }

    async fn blob<'a>(&self, path: &'a str) -> Result<(Option<Operator>, String, Option<&'a str>)> {
        match At::parse(path) {
            At::Blob {
                sub,
                account,
                container,
                path: rest,
            } => Ok((
                Some(self.operator(sub, account, container).await?),
                format!("{sub}/{account}/{container}/"),
                Some(rest),
            )),
            _ => Ok((None, String::new(), None)),
        }
    }

    /// Switch `account` to its access key (for users without a data role).
    /// Fetches the key once; it stays in memory for this session only.
    pub async fn use_account_key(&self, path: &str) -> Result<()> {
        let (At::Account(sub, account) | At::Blob { sub, account, .. }) = At::parse(path) else {
            bail!("Choose a storage account first");
        };
        let info = self.account(sub, account).await?;
        if info.properties.allow_shared_key_access == Some(false) {
            bail!("“{account}” has access keys turned off, so only a data role can open it");
        }
        let token = self.arm_token(sub).await?;
        let key = arm::account_key(&self.http, &token, &info).await?;
        self.keys
            .lock()
            .unwrap()
            .insert((sub.to_string(), account.to_string()), key);
        // Rebuild this account's operators with the key.
        self.operators
            .lock()
            .unwrap()
            .retain(|(s, a, _), _| !(s == sub && a == account));
        Ok(())
    }

    async fn load_subscriptions(&self) -> Result<Vec<Subscription>> {
        let home = self.tokens.get(&self.home_tenant, ARM_SCOPE).await?;
        let mut tenants: Vec<String> = arm::tenants(&self.http, &home.token)
            .await?
            .into_iter()
            .map(|t| t.tenant_id)
            .collect();
        if !tenants.contains(&self.home_tenant) {
            tenants.insert(0, self.home_tenant.clone());
        }
        let mut found = Vec::new();
        let mut errors = Vec::new();
        for tenant in tenants {
            // A tenant may need MFA or block this app; show the rest anyway.
            let result = async {
                let token = self.tokens.get(&tenant, ARM_SCOPE).await?;
                arm::subscriptions(&self.http, &token.token).await
            }
            .await;
            match result {
                Ok(subs) => found.extend(subs),
                Err(e) => errors.push(e),
            }
        }
        if found.is_empty()
            && let Some(e) = errors.into_iter().next()
        {
            return Err(e);
        }
        found.retain(|s| s.state.is_empty() || s.state == "Enabled" || s.state == "PastDue");
        // A subscription can be listed under more than one tenant (guests).
        let mut seen = std::collections::HashSet::new();
        found.retain(|s| seen.insert(s.subscription_id.clone()));
        let mut cache = self.subscriptions.lock().unwrap();
        for s in &found {
            cache.insert(s.subscription_id.clone(), s.clone());
        }
        Ok(found)
    }

    async fn subscription(&self, sub: &str) -> Result<Subscription> {
        if let Some(s) = self.subscriptions.lock().unwrap().get(sub) {
            return Ok(s.clone());
        }
        self.load_subscriptions().await?;
        self.subscriptions
            .lock()
            .unwrap()
            .get(sub)
            .cloned()
            .ok_or_else(|| anyhow!("Subscription {sub} isn't available to this account"))
    }

    async fn arm_token(&self, sub: &str) -> Result<String> {
        let tenant = self.subscription(sub).await?.tenant_id;
        Ok(self.tokens.get(&tenant, ARM_SCOPE).await?.token)
    }

    async fn load_accounts(&self, sub: &str) -> Result<Vec<StorageAccount>> {
        let token = self.arm_token(sub).await?;
        let accounts = arm::storage_accounts(&self.http, &token, sub).await?;
        let mut cache = self.accounts.lock().unwrap();
        for a in &accounts {
            cache.insert((sub.to_string(), a.name.clone()), a.clone());
        }
        Ok(accounts)
    }

    async fn account(&self, sub: &str, name: &str) -> Result<StorageAccount> {
        let key = (sub.to_string(), name.to_string());
        if let Some(a) = self.accounts.lock().unwrap().get(&key) {
            return Ok(a.clone());
        }
        self.load_accounts(sub).await?;
        self.accounts
            .lock()
            .unwrap()
            .get(&key)
            .cloned()
            .ok_or_else(|| anyhow!("Storage account “{name}” wasn't found"))
    }

    async fn operator(&self, sub: &str, account: &str, container: &str) -> Result<Operator> {
        let key = (sub.to_string(), account.to_string(), container.to_string());
        if let Some(op) = self.operators.lock().unwrap().get(&key) {
            return Ok(op.clone());
        }
        let info = self.account(sub, account).await?;
        let builder = Azblob::default()
            .endpoint(&info.blob_endpoint())
            .container(container);
        let account_key = self
            .keys
            .lock()
            .unwrap()
            .get(&(sub.to_string(), account.to_string()))
            .cloned();
        let builder = match account_key {
            Some(k) => builder.account_name(account).account_key(&k),
            None => builder.credential_provider(EntraCredential {
                tokens: self.tokens.clone(),
                tenant: self.subscription(sub).await?.tenant_id,
            }),
        };
        let op = Operator::new(builder)?;
        self.operators.lock().unwrap().insert(key, op.clone());
        Ok(op)
    }
}

/// Marks a "no data role" failure so the browser can offer account keys.
#[derive(Debug)]
pub struct DataAccessDenied(pub String);

impl std::fmt::Display for DataAccessDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Your account can see this container but can't read its files. Ask for the \
             “Storage Blob Data Reader” (or Contributor) role, or use the account key. ({})",
            self.0
        )
    }
}

impl std::error::Error for DataAccessDenied {}

/// Turn a 403 from the blob API into [`DataAccessDenied`].
fn explain_denied(e: anyhow::Error) -> anyhow::Error {
    let denied = e.chain().any(|c| {
        c.downcast_ref::<opendal::Error>()
            .is_some_and(|o| o.kind() == opendal::ErrorKind::PermissionDenied)
    });
    if denied {
        let first = format!("{e}");
        anyhow::Error::new(DataAccessDenied(first))
    } else {
        e
    }
}

/// Hands OpenDAL the user's storage token for one tenant, refreshing as needed.
struct EntraCredential {
    tokens: Arc<Tokens>,
    tenant: String,
}

impl std::fmt::Debug for EntraCredential {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntraCredential")
            .field("tenant", &self.tenant)
            .finish_non_exhaustive()
    }
}

impl ProvideCredential for EntraCredential {
    type Credential = Credential;

    async fn provide_credential(
        &self,
        _: &Context,
    ) -> opendal::reqsign_core::Result<Option<Credential>> {
        let token = self
            .tokens
            .get(&self.tenant, STORAGE_SCOPE)
            .await
            .map_err(|e| opendal::reqsign_core::Error::unexpected(format!("{e:#}")))?;
        let secs = token
            .expires_at
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or_default();
        Ok(Some(Credential::with_bearer_token(
            &token.token,
            Timestamp::from_second(secs).ok(),
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_map_to_levels() {
        assert_eq!(At::parse(""), At::Root);
        assert_eq!(At::parse("/"), At::Root);
        assert_eq!(At::parse("s1/"), At::Subscription("s1"));
        assert_eq!(At::parse("s1/acct/"), At::Account("s1", "acct"));
        assert_eq!(
            At::parse("s1/acct/c/"),
            At::Blob {
                sub: "s1",
                account: "acct",
                container: "c",
                path: ""
            }
        );
        assert_eq!(
            At::parse("s1/acct/c/photos/2024/a.jpg"),
            At::Blob {
                sub: "s1",
                account: "acct",
                container: "c",
                path: "photos/2024/a.jpg"
            }
        );
    }

    #[test]
    fn only_containers_are_writable() {
        assert!(!At::parse("").writable());
        assert!(!At::parse("s1/").writable());
        assert!(!At::parse("s1/acct/").writable());
        assert!(At::parse("s1/acct/c/").writable());
        assert!(At::parse("s1/acct/c/dir/").writable());
    }
}
