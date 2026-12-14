//! What the browser browses: one OpenDAL operator (a folder, bucket or
//! container), or a signed-in Azure account whose top levels are
//! subscriptions, storage accounts and containers. Same operations either way;
//! must run on the Tokio runtime like `ops`.

use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use opendal::Operator;

use super::azure::AzureSession;
use super::azure::session::At;
use super::ops::{self, Details, Item};

#[derive(Clone)]
pub enum Source {
    Op(Operator),
    Azure(Arc<AzureSession>),
}

impl Source {
    pub async fn list(&self, dir: &str) -> Result<Vec<Item>> {
        match self {
            Source::Op(op) => ops::list(op, dir).await,
            Source::Azure(s) => s.list(dir).await,
        }
    }

    pub async fn stat(&self, path: &str) -> Result<Details> {
        match self {
            Source::Op(op) => ops::stat(op, path).await,
            Source::Azure(s) => s.stat(path).await,
        }
    }

    pub async fn download(
        &self,
        path: &str,
        dest: &Path,
        progress: impl FnMut(u64) + Send,
    ) -> Result<u64> {
        let (op, path) = self.resolve(path).await?;
        ops::download(&op, path, dest, progress).await
    }

    pub async fn upload(
        &self,
        src: &Path,
        dest: &str,
        progress: impl FnMut(u64) + Send,
    ) -> Result<u64> {
        let (op, dest) = self.resolve(dest).await?;
        ops::upload(&op, src, dest, progress).await
    }

    pub async fn delete(&self, path: &str) -> Result<()> {
        let (op, path) = self.resolve(path).await?;
        ops::delete(&op, path).await
    }

    /// Create folder `name` in `parent`; returns its full path.
    pub async fn create_dir(&self, parent: &str, name: &str) -> Result<String> {
        let (op, inner) = self.resolve(parent).await?;
        let created = ops::create_dir(&op, inner, name).await?;
        // Put back the part of the path above the container.
        Ok(format!(
            "{}{created}",
            &parent[..parent.len() - inner.len()]
        ))
    }

    /// Whether files can be added or removed in `dir`. False at the Azure
    /// levels above containers.
    pub fn writable(&self, dir: &str) -> bool {
        match self {
            Source::Op(_) => true,
            Source::Azure(_) => At::parse(dir).writable(),
        }
    }

    /// Display name for the folder at `path`, when it differs from the path
    /// segment (an Azure subscription's name instead of its id).
    pub fn label(&self, path: &str) -> Option<String> {
        match self {
            Source::Op(_) => None,
            Source::Azure(s) => s.label(path),
        }
    }

    pub fn azure(&self) -> Option<&Arc<AzureSession>> {
        match self {
            Source::Azure(s) => Some(s),
            Source::Op(_) => None,
        }
    }

    async fn resolve<'a>(&self, path: &'a str) -> Result<(Operator, &'a str)> {
        match self {
            Source::Op(op) => Ok((op.clone(), path)),
            Source::Azure(s) => s.blob_operator(path).await,
        }
    }
}
