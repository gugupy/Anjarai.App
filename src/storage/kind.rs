use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// What a field's "Browse…" button should pick, if it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Browse {
    Directory,
    File,
}

/// A single configurable option for a backend, used to render the connection form.
#[derive(Debug, Clone, Copy)]
pub struct Field {
    /// OpenDAL option key, e.g. `root`, `bucket`, `secret_access_key`.
    pub key: &'static str,
    pub label: &'static str,
    pub placeholder: &'static str,
    /// Secret fields are stored in the OS keychain, never in the TOML config.
    pub secret: bool,
    pub required: bool,
    /// Show a native file/folder picker next to the input.
    pub browse: Option<Browse>,
    /// Set by the app, never typed in the form (e.g. a sign-in token).
    pub hidden: bool,
}

impl Field {
    const fn text(key: &'static str, label: &'static str, placeholder: &'static str) -> Self {
        Self {
            key,
            label,
            placeholder,
            secret: false,
            required: false,
            browse: None,
            hidden: false,
        }
    }
    const fn required(mut self) -> Self {
        self.required = true;
        self
    }
    const fn secret(mut self) -> Self {
        self.secret = true;
        self
    }
    const fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }
    const fn browse(mut self, kind: Browse) -> Self {
        self.browse = Some(kind);
        self
    }
}

const ROOT_PREFIX: Field = Field::text("root", "Root prefix", "Optional, e.g. /backups");

/// Supported storage backends. Adding a cloud backend = enable the opendal
/// `services-*` feature, add a variant here, and describe its fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackendKind {
    Fs,
    S3,
    Gcs,
    Azblob,
    /// A Microsoft account signed in with "Sign in with Microsoft": every
    /// storage account it can reach, not one container.
    #[serde(rename = "azure_account")]
    AzureAccount,
}

impl BackendKind {
    pub const ALL: &'static [BackendKind] = &[
        BackendKind::Fs,
        BackendKind::S3,
        BackendKind::Gcs,
        BackendKind::Azblob,
        BackendKind::AzureAccount,
    ];

    /// OpenDAL scheme string passed to `Operator::via_iter`.
    pub fn scheme(self) -> &'static str {
        match self {
            BackendKind::Fs => "fs",
            BackendKind::S3 => "s3",
            BackendKind::Gcs => "gcs",
            BackendKind::Azblob => "azblob",
            BackendKind::AzureAccount => "azure",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BackendKind::Fs => "Local filesystem",
            BackendKind::S3 => "Amazon S3",
            BackendKind::Gcs => "Google Cloud Storage",
            BackendKind::Azblob => "Azure Blob",
            BackendKind::AzureAccount => "Microsoft Azure",
        }
    }

    /// Emoji for the backend. The UI uses native macOS icons instead
    /// (`ui::backend_icon`) and falls back to this on other systems.
    pub fn icon(self) -> &'static str {
        match self {
            BackendKind::Fs => "🗂",
            BackendKind::S3 => "🪣",
            BackendKind::Gcs => "🌐",
            BackendKind::Azblob => "☁️",
            BackendKind::AzureAccount => "🔑",
        }
    }

    /// One-line description shown in the backend picker.
    pub fn description(self) -> &'static str {
        match self {
            BackendKind::Fs => "Folders on this computer",
            BackendKind::S3 => "AWS S3 and S3-compatible storage (R2, MinIO, Wasabi…)",
            BackendKind::Gcs => "Google Cloud Storage buckets",
            BackendKind::Azblob => "One Azure Blob container, with an account key or SAS token",
            BackendKind::AzureAccount => {
                "Sign in with Microsoft to browse all your storage accounts"
            }
        }
    }

    /// Extra search terms for the backend picker (besides label and scheme).
    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            BackendKind::Fs => &["local", "disk", "file", "folder", "directory"],
            BackendKind::S3 => &[
                "aws",
                "amazon",
                "bucket",
                "minio",
                "r2",
                "cloudflare",
                "wasabi",
                "digitalocean",
                "spaces",
                "backblaze",
                "ceph",
                "cloud",
            ],
            BackendKind::Gcs => &["gcp", "google", "gcs", "bucket", "gs", "cloud"],
            BackendKind::Azblob => &[
                "azure",
                "microsoft",
                "blob",
                "container",
                "azurite",
                "cloud",
            ],
            BackendKind::AzureAccount => &[
                "azure",
                "microsoft",
                "sign in",
                "login",
                "entra",
                "subscription",
                "storage account",
                "blob",
                "cloud",
            ],
        }
    }

    /// Case-insensitive match against label, scheme, description and keywords.
    /// Every whitespace-separated term in `query` must match somewhere.
    pub fn matches(self, query: &str) -> bool {
        let haystack = format!(
            "{} {} {} {}",
            self.label(),
            self.scheme(),
            self.description(),
            self.keywords().join(" ")
        )
        .to_lowercase();
        query
            .to_lowercase()
            .split_whitespace()
            .all(|term| haystack.contains(term))
    }

    pub fn fields(self) -> &'static [Field] {
        match self {
            BackendKind::Fs => {
                const FIELDS: &[Field] =
                    &[Field::text("root", "Root directory", "/Users/me/Documents")
                        .required()
                        .browse(Browse::Directory)];
                FIELDS
            }
            BackendKind::S3 => {
                const FIELDS: &[Field] = &[
                    Field::text("bucket", "Bucket", "my-bucket").required(),
                    Field::text(
                        "region",
                        "Region",
                        "e.g. eu-west-1 — default: $AWS_REGION, then us-east-1",
                    ),
                    Field::text(
                        "access_key_id",
                        "Access key ID",
                        "Optional — falls back to ~/.aws profile / env",
                    ),
                    Field::text("secret_access_key", "Secret access key", "Optional").secret(),
                    Field::text(
                        "session_token",
                        "Session token",
                        "Optional, for temporary credentials",
                    )
                    .secret(),
                    Field::text(
                        "endpoint",
                        "Endpoint",
                        "Default: AWS. MinIO: http://127.0.0.1:9000",
                    ),
                    ROOT_PREFIX,
                ];
                FIELDS
            }
            BackendKind::Gcs => {
                const FIELDS: &[Field] = &[
                    Field::text("bucket", "Bucket", "my-bucket").required(),
                    Field::text(
                        "credential_path",
                        "Service account JSON",
                        "Optional — default: gcloud application-default credentials",
                    )
                    .browse(Browse::File),
                    Field::text(
                        "endpoint",
                        "Endpoint",
                        "Default: https://storage.googleapis.com",
                    ),
                    ROOT_PREFIX,
                ];
                FIELDS
            }
            BackendKind::Azblob => {
                const FIELDS: &[Field] = &[
                    Field::text("account_name", "Storage account", "mystorageaccount").required(),
                    Field::text("container", "Container", "my-container").required(),
                    Field::text(
                        "account_key",
                        "Account key",
                        "Optional if using a SAS token or Azure env credentials",
                    )
                    .secret(),
                    Field::text("sas_token", "SAS token", "Optional").secret(),
                    Field::text(
                        "endpoint",
                        "Endpoint",
                        "Default: https://<account>.blob.core.windows.net",
                    ),
                    ROOT_PREFIX,
                ];
                FIELDS
            }
            BackendKind::AzureAccount => {
                const FIELDS: &[Field] = &[
                    Field::text(
                        "directory",
                        "Azure directory · needed for personal accounts",
                        "e.g. yournamegmail.onmicrosoft.com; empty for work accounts",
                    ),
                    // Filled in by "Sign in with Microsoft", not typed.
                    Field::text("username", "Account", "").hidden(),
                    Field::text("home_tenant", "Tenant", "").hidden(),
                    Field::text(crate::storage::azure::auth::REFRESH_TOKEN, "Sign-in", "")
                        .secret()
                        .hidden(),
                ];
                FIELDS
            }
        }
    }

    /// Fill in derived defaults before handing options to OpenDAL.
    pub fn apply_defaults(self, options: &mut BTreeMap<String, String>) {
        let is_set = |options: &BTreeMap<String, String>, key: &str| {
            options.get(key).is_some_and(|v| !v.is_empty())
        };
        match self {
            BackendKind::Fs | BackendKind::AzureAccount => {}
            BackendKind::S3 => {
                // Only a fallback: an explicit region or $AWS_REGION still wins.
                if !is_set(options, "region") {
                    options.insert("default_region".into(), "us-east-1".into());
                }
            }
            BackendKind::Gcs => {
                // Local emulators (fake-gcs-server) don't accept signed requests.
                let local = options
                    .get("endpoint")
                    .is_some_and(|e| is_local_endpoint(e));
                if local && !is_set(options, "credential_path") {
                    options.insert("skip_signature".into(), "true".into());
                }
            }
            BackendKind::Azblob => {
                if !is_set(options, "endpoint")
                    && let Some(account) = options.get("account_name").filter(|v| !v.is_empty())
                {
                    let endpoint = format!("https://{account}.blob.core.windows.net");
                    options.insert("endpoint".into(), endpoint);
                }
            }
        }
    }
}

/// `http(s)://localhost…` or `http(s)://127.0.0.1…`
pub fn is_local_endpoint(endpoint: &str) -> bool {
    let host = endpoint
        .trim()
        .trim_start_matches("http://")
        .trim_start_matches("https://");
    host.starts_with("localhost") || host.starts_with("127.0.0.1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn azblob_endpoint_defaults_from_account() {
        let mut opts = BTreeMap::from([("account_name".to_string(), "acct".to_string())]);
        BackendKind::Azblob.apply_defaults(&mut opts);
        assert_eq!(opts["endpoint"], "https://acct.blob.core.windows.net");

        let mut opts = BTreeMap::from([
            ("account_name".to_string(), "acct".to_string()),
            (
                "endpoint".to_string(),
                "http://127.0.0.1:10000/devstoreaccount1".to_string(),
            ),
        ]);
        BackendKind::Azblob.apply_defaults(&mut opts);
        assert_eq!(opts["endpoint"], "http://127.0.0.1:10000/devstoreaccount1");
    }

    #[test]
    fn s3_region_fallback_only_when_unset() {
        let mut opts = BTreeMap::from([("bucket".to_string(), "b".to_string())]);
        BackendKind::S3.apply_defaults(&mut opts);
        assert_eq!(opts["default_region"], "us-east-1");
        assert!(!opts.contains_key("region"));

        let mut opts = BTreeMap::from([("region".to_string(), "eu-west-1".to_string())]);
        BackendKind::S3.apply_defaults(&mut opts);
        assert!(!opts.contains_key("default_region"));
    }

    #[test]
    fn gcs_emulator_skips_signing() {
        let mut opts =
            BTreeMap::from([("endpoint".to_string(), "http://127.0.0.1:4443".to_string())]);
        BackendKind::Gcs.apply_defaults(&mut opts);
        assert_eq!(opts["skip_signature"], "true");

        let mut opts = BTreeMap::new();
        BackendKind::Gcs.apply_defaults(&mut opts);
        assert!(!opts.contains_key("skip_signature"), "real GCS must sign");
    }

    #[test]
    fn cloud_operators_build() {
        let s3 = BTreeMap::from([
            ("bucket".to_string(), "b".to_string()),
            ("region".to_string(), "us-east-1".to_string()),
            ("access_key_id".to_string(), "AK".to_string()),
            ("secret_access_key".to_string(), "SK".to_string()),
        ]);
        let op = opendal::Operator::via_iter(BackendKind::S3.scheme(), s3).unwrap();
        assert_eq!(op.info().name(), "b");

        let mut gcs = BTreeMap::from([
            ("bucket".to_string(), "g".to_string()),
            ("endpoint".to_string(), "http://127.0.0.1:4443".to_string()),
        ]);
        BackendKind::Gcs.apply_defaults(&mut gcs);
        let op = opendal::Operator::via_iter(BackendKind::Gcs.scheme(), gcs).unwrap();
        assert_eq!(op.info().name(), "g");
    }

    #[test]
    fn search_matching() {
        assert!(BackendKind::S3.matches("minio"));
        assert!(BackendKind::S3.matches("cloudflare r2"));
        assert!(BackendKind::Gcs.matches("gcp"));
        assert!(BackendKind::Gcs.matches("google bucket"));
        assert!(!BackendKind::Gcs.matches("aws"));
        assert!(BackendKind::Azblob.matches(""));
        assert!(BackendKind::Azblob.matches("AZ"));
        assert!(BackendKind::Azblob.matches("microsoft blob"));
        assert!(!BackendKind::Azblob.matches("local"));
        assert!(BackendKind::Fs.matches("local folder"));
        assert!(!BackendKind::Fs.matches("azure"));
    }

    #[test]
    fn azblob_operator_builds() {
        let mut opts = BTreeMap::from([
            ("account_name".to_string(), "acct".to_string()),
            ("container".to_string(), "c".to_string()),
            ("account_key".to_string(), "a2V5".to_string()),
        ]);
        BackendKind::Azblob.apply_defaults(&mut opts);
        let op = opendal::Operator::via_iter(BackendKind::Azblob.scheme(), opts).unwrap();
        assert_eq!(op.info().name(), "c");
    }
}
