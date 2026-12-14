pub mod azure;
pub mod config;
pub mod detect;
mod kind;
pub mod ops;
pub mod secrets;
pub mod source;

use std::collections::BTreeMap;

use anyhow::{Result, bail};
use opendal::Operator;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use kind::{BackendKind, Browse, Field};
pub use source::Source;

/// A saved storage connection. `options` holds non-secret OpenDAL options;
/// secret options are fetched from the keychain when building the operator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Connection {
    pub id: Uuid,
    pub name: String,
    pub kind: BackendKind,
    #[serde(default)]
    pub options: BTreeMap<String, String>,
}

impl Connection {
    pub fn new<'a>(
        name: impl Into<String>,
        kind: BackendKind,
        options: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            kind,
            options: options
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// Short description shown under the connection name in the sidebar.
    pub fn subtitle(&self) -> String {
        match self.kind {
            BackendKind::Fs => self.options.get("root").cloned().unwrap_or_default(),
            BackendKind::S3 => {
                let opt = |k: &str| self.options.get(k).map(String::as_str).unwrap_or_default();
                let place = match (opt("endpoint"), opt("region")) {
                    ("", "") => "AWS".to_string(),
                    ("", region) => format!("AWS {region}"),
                    (endpoint, _) => endpoint
                        .trim_start_matches("https://")
                        .trim_start_matches("http://")
                        .to_string(),
                };
                format!("s3://{} · {place}", opt("bucket"))
            }
            BackendKind::Gcs => {
                let bucket = self
                    .options
                    .get("bucket")
                    .map(String::as_str)
                    .unwrap_or_default();
                format!("gs://{bucket}")
            }
            BackendKind::Azblob => {
                let opt = |k: &str| self.options.get(k).map(String::as_str).unwrap_or_default();
                format!("{}/{}", opt("account_name"), opt("container"))
            }
            BackendKind::AzureAccount => self.options.get("username").cloned().unwrap_or_default(),
        }
    }
}

/// Open a connection for browsing.
pub fn open(conn: &Connection) -> Result<Source> {
    match conn.kind {
        BackendKind::AzureAccount => {
            let tenant = conn
                .options
                .get("home_tenant")
                .map(String::as_str)
                .unwrap_or("organizations");
            Ok(Source::Azure(std::sync::Arc::new(
                azure::AzureSession::open(conn.id, tenant)?,
            )))
        }
        _ => Ok(Source::Op(build_operator(conn)?)),
    }
}

/// Build an OpenDAL operator for a connection, merging in keychain secrets.
pub fn build_operator(conn: &Connection) -> Result<Operator> {
    let mut options = conn.options.clone();
    for field in conn.kind.fields() {
        if field.secret
            && let Some(v) = secrets::get(conn.id, field.key)?
        {
            options.insert(field.key.to_string(), v);
        }
        if field.required && options.get(field.key).is_none_or(|v| v.is_empty()) {
            bail!("{} is required", field.label);
        }
    }
    conn.kind.apply_defaults(&mut options);
    Ok(Operator::via_iter(conn.kind.scheme(), options)?)
}
