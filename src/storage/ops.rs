//! Async storage operations. These must run on the Tokio runtime (see `runtime.rs`).

use std::path::Path;

use anyhow::{Context, Result};
use futures::TryStreamExt;
use opendal::{Buffer, EntryMode, Operator};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CHUNK: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Full path relative to the operator root; dirs end with `/`.
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    /// Size in bytes, from the listing. `None` for folders.
    pub size: Option<u64>,
    /// Last modified, as Unix seconds, when the listing provides it.
    /// Every bundled backend does for files; folders often have none.
    pub modified: Option<i64>,
    /// What this entry is, when it isn't a plain file or folder (e.g. an Azure
    /// "Storage account"); shown in the Kind column.
    pub kind: Option<&'static str>,
}

#[derive(Debug, Clone, Default)]
pub struct Details {
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
    /// Unix seconds.
    pub last_modified: Option<i64>,
    pub content_type: Option<String>,
    pub etag: Option<String>,
}

/// List the direct children of `dir` (`""` or `"/"` for root, otherwise ending in `/`).
/// Directories come first, then files, each sorted case-insensitively.
pub async fn list(op: &Operator, dir: &str) -> Result<Vec<Item>> {
    let entries = op
        .list(dir)
        .await
        .with_context(|| format!("listing {dir:?}"))?;
    let mut items: Vec<Item> = entries
        .into_iter()
        .filter(|e| {
            let p = e.path();
            p != dir && p != "/" && !p.is_empty()
        })
        .map(|e| {
            let meta = e.metadata();
            let is_dir = meta.mode() == EntryMode::DIR || e.path().ends_with('/');
            Item {
                is_dir,
                name: e.name().trim_end_matches('/').to_string(),
                path: e.path().to_string(),
                size: (!is_dir).then(|| meta.content_length()),
                modified: meta.last_modified().map(|t| t.into_inner().as_second()),
                kind: None,
            }
        })
        .collect();
    items.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(items)
}

pub async fn stat(op: &Operator, path: &str) -> Result<Details> {
    let meta = op
        .stat(path)
        .await
        .with_context(|| format!("stat {path:?}"))?;
    Ok(Details {
        path: path.to_string(),
        is_dir: meta.is_dir(),
        size: meta.content_length(),
        last_modified: meta.last_modified().map(|t| t.into_inner().as_second()),
        content_type: meta.content_type().map(str::to_string),
        etag: meta.etag().map(str::to_string),
    })
}

/// Stream a remote object to a local file, reporting cumulative bytes written.
pub async fn download(
    op: &Operator,
    path: &str,
    dest: &Path,
    mut progress: impl FnMut(u64) + Send,
) -> Result<u64> {
    let reader = op.reader(path).await?;
    let mut stream = reader.into_bytes_stream(..).await?;
    let mut file = tokio::fs::File::create(dest)
        .await
        .with_context(|| format!("creating {}", dest.display()))?;
    let mut total = 0u64;
    while let Some(chunk) = stream.try_next().await? {
        file.write_all(&chunk).await?;
        total += chunk.len() as u64;
        progress(total);
    }
    file.flush().await?;
    Ok(total)
}

/// Stream a local file to `dest` on the remote, reporting cumulative bytes sent.
pub async fn upload(
    op: &Operator,
    src: &Path,
    dest: &str,
    mut progress: impl FnMut(u64) + Send,
) -> Result<u64> {
    let mut file = tokio::fs::File::open(src)
        .await
        .with_context(|| format!("opening {}", src.display()))?;
    let mut writer = op.writer(dest).await?;
    let mut total = 0u64;
    loop {
        let mut buf = Vec::with_capacity(CHUNK);
        let n = (&mut file).take(CHUNK as u64).read_to_end(&mut buf).await?;
        if n == 0 {
            break;
        }
        if let Err(e) = writer.write(Buffer::from(buf)).await {
            let _ = writer.abort().await;
            return Err(e.into());
        }
        total += n as u64;
        progress(total);
    }
    writer.close().await?;
    Ok(total)
}

/// Delete a file, or a directory recursively.
pub async fn delete(op: &Operator, path: &str) -> Result<()> {
    if path.ends_with('/') {
        op.delete_with(path).recursive(true).await?;
    } else {
        op.delete(path).await?;
    }
    Ok(())
}

pub async fn create_dir(op: &Operator, parent: &str, name: &str) -> Result<String> {
    let path = format!("{parent}{}/", name.trim_matches('/'));
    op.create_dir(&path).await?;
    Ok(path)
}

/// Parent directory of a path: `a/b/c.txt` -> `a/b/`, `a/b/` -> `a/`, `a/` -> ``.
pub fn parent(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(i) => trimmed[..=i].to_string(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{BackendKind, Connection, build_operator};

    fn fs_op(root: &Path) -> Operator {
        let conn = Connection::new("t", BackendKind::Fs, [("root", root.to_str().unwrap())]);
        build_operator(&conn).unwrap()
    }

    #[tokio::test]
    async fn fs_round_trip() {
        let root = tempfile::tempdir().unwrap();
        exercise(&fs_op(root.path())).await;
    }

    // ---- Emulator round trips -------------------------------------------
    // Ignored by default. Start the emulators with `docker compose up -d`,
    // create an `explorer-test` bucket/container in each (see README), then:
    //     cargo test -- --ignored
    // Endpoints default to the docker-compose ports; override with
    // AZURITE_ENDPOINT / S3_ENDPOINT / GCS_ENDPOINT.

    /// Build an operator for `kind` under a fresh random root, so runs never collide.
    fn emulator_op(kind: BackendKind, options: &[(&str, String)]) -> Operator {
        let mut opts: std::collections::BTreeMap<String, String> = options
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        opts.insert("root".into(), format!("/run-{}/", uuid::Uuid::new_v4()));
        kind.apply_defaults(&mut opts);
        Operator::via_iter(kind.scheme(), opts).unwrap()
    }

    fn endpoint(var: &str, default: &str) -> String {
        std::env::var(var).unwrap_or_else(|_| default.to_string())
    }

    #[tokio::test]
    #[ignore]
    async fn azblob_round_trip() {
        use crate::storage::detect::{AZURITE_ACCOUNT, AZURITE_KEY};
        let op = emulator_op(
            BackendKind::Azblob,
            &[
                ("account_name", AZURITE_ACCOUNT.into()),
                ("account_key", AZURITE_KEY.into()),
                ("container", "explorer-test".into()),
                (
                    "endpoint",
                    endpoint(
                        "AZURITE_ENDPOINT",
                        "http://127.0.0.1:10000/devstoreaccount1",
                    ),
                ),
            ],
        );
        exercise(&op).await;
    }

    #[tokio::test]
    #[ignore]
    async fn s3_round_trip() {
        let op = emulator_op(
            BackendKind::S3,
            &[
                ("bucket", "explorer-test".into()),
                ("access_key_id", "rustfsadmin".into()),
                ("secret_access_key", "rustfsadmin".into()),
                ("endpoint", endpoint("S3_ENDPOINT", "http://127.0.0.1:9000")),
                // Don't pick up the developer's real ~/.aws profile.
                ("disable_config_load", "true".into()),
                ("disable_ec2_metadata", "true".into()),
            ],
        );
        exercise(&op).await;
    }

    #[tokio::test]
    #[ignore]
    async fn gcs_round_trip() {
        let op = emulator_op(
            BackendKind::Gcs,
            &[
                ("bucket", "explorer-test".into()),
                (
                    "endpoint",
                    endpoint("GCS_ENDPOINT", "http://127.0.0.1:4443"),
                ),
            ],
        );
        exercise(&op).await;
    }

    async fn exercise(op: &Operator) {
        let op = op.clone();
        let dir = create_dir(&op, "", "docs").await.unwrap();
        assert_eq!(dir, "docs/");

        let local = tempfile::tempdir().unwrap();
        let src = local.path().join("hello.txt");
        std::fs::write(&src, b"hello opendal").unwrap();
        let sent = upload(&op, &src, "docs/hello.txt", |_| {}).await.unwrap();
        assert_eq!(sent, 13);

        let root_items = list(&op, "").await.unwrap();
        assert_eq!(root_items.len(), 1);
        assert_eq!(root_items[0].path, "docs/");
        assert_eq!(root_items[0].name, "docs");
        assert!(root_items[0].is_dir);
        assert_eq!(root_items[0].size, None, "folders have no size");

        let items = list(&op, "docs/").await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "hello.txt");
        assert!(!items[0].is_dir);
        // Size and modified time come straight from the listing, no extra stat.
        assert_eq!(items[0].size, Some(13));
        let modified = items[0].modified.expect("listing reports modified time");
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        assert!(
            (modified - now).abs() < 3600,
            "modified should be about now"
        );

        let d = stat(&op, "docs/hello.txt").await.unwrap();
        assert_eq!(d.size, 13);

        let dest = local.path().join("out.txt");
        download(&op, "docs/hello.txt", &dest, |_| {})
            .await
            .unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"hello opendal");

        delete(&op, "docs/").await.unwrap();
        assert!(list(&op, "").await.unwrap().is_empty());
    }

    #[test]
    fn parent_paths() {
        assert_eq!(parent("a/b/c.txt"), "a/b/");
        assert_eq!(parent("a/b/"), "a/");
        assert_eq!(parent("a/"), "");
        assert_eq!(parent(""), "");
    }
}
