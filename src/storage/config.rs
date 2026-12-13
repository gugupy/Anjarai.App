//! Persists app settings and connections (non-secret fields only) to
//! `<config dir>/anjarai/connections.toml`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{BackendKind, Connection};
use crate::ui::theme::ThemeMode;

/// How many recent folders the home page remembers.
pub const MAX_RECENT: usize = 8;

/// A folder the user opened, shown on the home page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentLocation {
    pub connection: uuid::Uuid,
    /// Folder path relative to the connection root, ending in `/`.
    pub path: String,
    /// Unix timestamp (seconds).
    pub visited_at: u64,
}

/// Move `(connection, path)` to the front of `recent`, de-duplicating and
/// keeping at most [`MAX_RECENT`] entries. The root folder is not recorded
/// because the connection card already opens it.
pub fn record_recent(
    recent: &mut Vec<RecentLocation>,
    connection: uuid::Uuid,
    path: &str,
    now: u64,
) {
    if path.is_empty() {
        return;
    }
    recent.retain(|r| !(r.connection == connection && r.path == path));
    recent.insert(
        0,
        RecentLocation {
            connection,
            path: path.to_string(),
            visited_at: now,
        },
    );
    recent.truncate(MAX_RECENT);
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default, rename = "connection")]
    pub connections: Vec<Connection>,
    #[serde(default)]
    pub recent: Vec<RecentLocation>,
    /// Backends whose local-emulator prompt the user silenced ("Don't ask again").
    #[serde(default)]
    pub hidden_detections: Vec<BackendKind>,
    /// Legacy (≤ v0.1): Azurite-only flag; folded into `hidden_detections` on load.
    #[serde(default, skip_serializing)]
    pub(crate) hide_azurite_prompt: bool,
}

const FILE_NAME: &str = "connections.toml";

/// `<config dir>/anjarai/connections.toml`, moving a pre-rename
/// `<config dir>/my-app/` folder there first if needed.
pub fn default_path() -> Option<PathBuf> {
    let base = dirs::config_dir()?;
    migrate_legacy_dir(&base);
    Some(base.join(crate::brand::CONFIG_DIR).join(FILE_NAME))
}

/// One-time move of `<base>/my-app/` → `<base>/anjarai/`. Does nothing if the
/// new folder already exists or there is no legacy folder. Best effort: on
/// failure the app simply starts with fresh settings in the new folder.
fn migrate_legacy_dir(base: &Path) {
    let new = base.join(crate::brand::CONFIG_DIR);
    let old = base.join(crate::brand::LEGACY_NAME);
    if !new.exists() && old.join(FILE_NAME).is_file() {
        let _ = std::fs::rename(&old, &new);
    }
}

pub fn load(path: &Path) -> Result<Settings> {
    if !path.exists() {
        return Ok(Settings::default());
    }
    let text =
        std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let mut settings: Settings =
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    if std::mem::take(&mut settings.hide_azurite_prompt)
        && !settings.hidden_detections.contains(&BackendKind::Azblob)
    {
        settings.hidden_detections.push(BackendKind::Azblob);
    }
    Ok(settings)
}

pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Strip secret fields defensively; they belong in the keychain only.
    let mut settings = settings.clone();
    for c in &mut settings.connections {
        for f in c.kind.fields().iter().filter(|f| f.secret) {
            c.options.remove(f.key);
        }
    }
    let text = toml::to_string_pretty(&settings)?;
    std::fs::write(path, text).with_context(|| format!("writing {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::BackendKind;

    #[test]
    fn round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        let conn = Connection::new("Home", BackendKind::Fs, [("root", "/tmp")]);
        let mut recent = Vec::new();
        record_recent(&mut recent, conn.id, "docs/", 42);
        let settings = Settings {
            theme: ThemeMode::Light,
            connections: vec![conn.clone()],
            recent,
            hidden_detections: vec![BackendKind::S3],
            ..Default::default()
        };
        save(&path, &settings).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.theme, ThemeMode::Light);
        assert_eq!(loaded.recent, settings.recent);
        assert_eq!(loaded.hidden_detections, [BackendKind::S3]);
        assert_eq!(loaded.connections.len(), 1);
        assert_eq!(loaded.connections[0].id, conn.id);
        assert_eq!(
            loaded.connections[0]
                .options
                .get("root")
                .map(String::as_str),
            Some("/tmp")
        );
    }

    #[test]
    fn secrets_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        let conn = Connection::new(
            "Az",
            BackendKind::Azblob,
            [("account_name", "acct"), ("account_key", "TOP-SECRET")],
        );
        let settings = Settings {
            connections: vec![conn],
            ..Default::default()
        };
        save(&path, &settings).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("TOP-SECRET"));
        assert!(text.contains("acct"));
    }

    #[test]
    fn recent_dedupes_caps_and_skips_root() {
        let a = uuid::Uuid::new_v4();
        let b = uuid::Uuid::new_v4();
        let mut r = Vec::new();
        record_recent(&mut r, a, "", 1);
        assert!(r.is_empty(), "root is not recorded");

        record_recent(&mut r, a, "x/", 1);
        record_recent(&mut r, b, "x/", 2);
        record_recent(&mut r, a, "x/", 3); // revisit moves to front, no duplicate
        assert_eq!(r.len(), 2);
        assert_eq!((r[0].connection, r[0].visited_at), (a, 3));
        assert_eq!(r[1].connection, b);

        for i in 0..20 {
            record_recent(&mut r, a, &format!("d{i}/"), 10 + i);
        }
        assert_eq!(r.len(), MAX_RECENT);
        assert_eq!(r[0].path, "d19/");
    }

    #[test]
    fn missing_file_is_default() {
        let dir = tempfile::tempdir().unwrap();
        let s = load(&dir.path().join("nope.toml")).unwrap();
        assert!(s.connections.is_empty());
        assert_eq!(s.theme, ThemeMode::System);
    }

    #[test]
    fn legacy_config_dir_is_moved_once() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join("my-app");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(FILE_NAME), "theme = \"dark\"\n").unwrap();

        migrate_legacy_dir(base.path());
        let new = base.path().join("anjarai").join(FILE_NAME);
        assert!(new.is_file());
        assert!(!old.exists());
        assert_eq!(load(&new).unwrap().theme, ThemeMode::Dark);

        // A later legacy folder never overwrites existing settings.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join(FILE_NAME), "theme = \"light\"\n").unwrap();
        migrate_legacy_dir(base.path());
        assert_eq!(load(&new).unwrap().theme, ThemeMode::Dark);
    }

    #[test]
    fn legacy_azurite_flag_is_migrated() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        std::fs::write(&path, "hide_azurite_prompt = true\n").unwrap();
        let s = load(&path).unwrap();
        assert_eq!(s.hidden_detections, [BackendKind::Azblob]);
        save(&path, &s).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains("hide_azurite_prompt"),
            "legacy key is not written back"
        );
        assert!(text.contains("azblob"));
    }

    #[test]
    fn old_file_without_theme_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.toml");
        std::fs::write(&path, "[[connection]]\nid = \"6f1c1d2e-0000-4000-8000-000000000000\"\nname = \"x\"\nkind = \"fs\"\n[connection.options]\nroot = \"/tmp\"\n").unwrap();
        let s = load(&path).unwrap();
        assert_eq!(s.theme, ThemeMode::System);
        assert_eq!(s.connections.len(), 1);
    }
}
