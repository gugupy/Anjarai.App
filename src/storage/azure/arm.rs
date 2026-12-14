//! Azure Resource Manager (management.azure.com) calls used to discover what
//! the signed-in user can reach: tenants › subscriptions › storage accounts ›
//! containers. Listing containers here (rather than through the blob API)
//! needs only management "Reader" rights, so the tree shows up even where the
//! user has no data role yet.

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;

const ARM: &str = "https://management.azure.com";
const SUBSCRIPTIONS_API: &str = "2022-12-01";
const STORAGE_API: &str = "2023-05-01";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tenant {
    pub tenant_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub subscription_id: String,
    pub display_name: String,
    pub tenant_id: String,
    #[serde(default)]
    pub state: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StorageAccount {
    /// `/subscriptions/{sub}/resourceGroups/{rg}/providers/Microsoft.Storage/storageAccounts/{name}`
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub properties: AccountProperties,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProperties {
    #[serde(default)]
    pub primary_endpoints: Endpoints,
    /// `Some(false)` when account keys are turned off (Entra ID only).
    pub allow_shared_key_access: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Endpoints {
    pub blob: Option<String>,
}

impl StorageAccount {
    /// The blob endpoint, e.g. `https://acct.blob.core.windows.net`.
    pub fn blob_endpoint(&self) -> String {
        self.properties
            .primary_endpoints
            .blob
            .as_deref()
            .map(|e| e.trim_end_matches('/').to_string())
            .unwrap_or_else(|| format!("https://{}.blob.core.windows.net", self.name))
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Container {
    pub name: String,
}

#[derive(Deserialize)]
struct Page<T> {
    value: Vec<T>,
    #[serde(rename = "nextLink")]
    next_link: Option<String>,
}

#[derive(Deserialize)]
struct ArmErrorBody {
    error: ArmError,
}

#[derive(Deserialize)]
struct ArmError {
    code: String,
    message: String,
}

/// GET every page of a list endpoint.
async fn get_all<T: DeserializeOwned>(
    http: &reqwest::Client,
    token: &str,
    url: String,
) -> Result<Vec<T>> {
    let mut out = Vec::new();
    let mut next = Some(url);
    while let Some(url) = next {
        let response = http.get(&url).bearer_auth(token).send().await?;
        let page: Page<T> = parse(response).await?;
        out.extend(page.value);
        next = page.next_link.filter(|l| !l.is_empty());
    }
    Ok(out)
}

async fn parse<T: DeserializeOwned>(response: reqwest::Response) -> Result<T> {
    let status = response.status();
    let body = response.bytes().await?;
    if status.is_success() {
        return serde_json::from_slice(&body).context("reading Azure's response");
    }
    match serde_json::from_slice::<ArmErrorBody>(&body) {
        Ok(e) => bail!("{} ({})", e.error.message, e.error.code),
        Err(_) => bail!("Azure returned {status}"),
    }
}

pub async fn tenants(http: &reqwest::Client, token: &str) -> Result<Vec<Tenant>> {
    get_all(
        http,
        token,
        format!("{ARM}/tenants?api-version={SUBSCRIPTIONS_API}"),
    )
    .await
}

pub async fn subscriptions(http: &reqwest::Client, token: &str) -> Result<Vec<Subscription>> {
    get_all(
        http,
        token,
        format!("{ARM}/subscriptions?api-version={SUBSCRIPTIONS_API}"),
    )
    .await
}

pub async fn storage_accounts(
    http: &reqwest::Client,
    token: &str,
    subscription: &str,
) -> Result<Vec<StorageAccount>> {
    get_all(
        http,
        token,
        format!(
            "{ARM}/subscriptions/{subscription}/providers/Microsoft.Storage/storageAccounts?api-version={STORAGE_API}"
        ),
    )
    .await
}

pub async fn containers(
    http: &reqwest::Client,
    token: &str,
    account: &StorageAccount,
) -> Result<Vec<Container>> {
    get_all(
        http,
        token,
        format!(
            "{ARM}{}/blobServices/default/containers?api-version={STORAGE_API}",
            account.id
        ),
    )
    .await
}

/// The account's first access key. Needs `listKeys` permission (Contributor or
/// Owner); fails if the account has key access turned off.
pub async fn account_key(
    http: &reqwest::Client,
    token: &str,
    account: &StorageAccount,
) -> Result<String> {
    #[derive(Deserialize)]
    struct Keys {
        keys: Vec<Key>,
    }
    #[derive(Deserialize)]
    struct Key {
        value: String,
    }
    let response = http
        .post(format!(
            "{ARM}{}/listKeys?api-version={STORAGE_API}",
            account.id
        ))
        .bearer_auth(token)
        .header(reqwest::header::CONTENT_LENGTH, 0)
        .send()
        .await?;
    let keys: Keys = parse(response).await?;
    keys.keys
        .into_iter()
        .next()
        .map(|k| k.value)
        .ok_or_else(|| anyhow!("The storage account has no access keys"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_list_pages() {
        let page: Page<Subscription> = serde_json::from_str(
            r#"{"value":[{"id":"/subscriptions/s1","subscriptionId":"s1","displayName":"Pay-As-You-Go",
                "tenantId":"t1","state":"Enabled"}],"nextLink":"https://management.azure.com/next"}"#,
        )
        .unwrap();
        assert_eq!(page.value[0].display_name, "Pay-As-You-Go");
        assert_eq!(page.value[0].tenant_id, "t1");
        assert_eq!(
            page.next_link.as_deref(),
            Some("https://management.azure.com/next")
        );

        let page: Page<StorageAccount> = serde_json::from_str(
            r#"{"value":[{"id":"/subscriptions/s1/resourceGroups/rg/providers/Microsoft.Storage/storageAccounts/acct",
                "name":"acct","location":"westeurope","kind":"StorageV2",
                "properties":{"primaryEndpoints":{"blob":"https://acct.blob.core.windows.net/"}}},
                {"id":"/x","name":"bare"}]}"#,
        )
        .unwrap();
        assert!(page.next_link.is_none());
        assert_eq!(
            page.value[0].blob_endpoint(),
            "https://acct.blob.core.windows.net"
        );
        assert_eq!(
            page.value[1].blob_endpoint(),
            "https://bare.blob.core.windows.net"
        );
    }

    #[test]
    fn parses_errors() {
        let e: ArmErrorBody = serde_json::from_str(
            r#"{"error":{"code":"AuthorizationFailed","message":"No access"}}"#,
        )
        .unwrap();
        assert_eq!(e.error.code, "AuthorizationFailed");
    }
}
