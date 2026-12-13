//! Product identity, kept in one place.

pub const APP_NAME: &str = "Anjarai";
pub const TAGLINE: &str = "Browse local folders and cloud storage in one place.";
pub const WEBSITE: &str = "https://anjarai.app";
/// `WEBSITE` without the scheme, for display.
pub const WEBSITE_LABEL: &str = "anjarai.app";
/// Reverse-DNS id: Linux/Wayland app id and OS keychain service name.
pub const APP_ID: &str = "app.anjarai";
/// Folder name under the OS config directory.
pub const CONFIG_DIR: &str = "anjarai";

/// Name used before the rename; only read for one-time migration.
pub const LEGACY_NAME: &str = "my-app";

/// The app icon (two-colour, from `assets/icon/`), embedded in the binary.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon/anjarai-512.png");

/// The app icon as a GPUI image, for use with `gpui::img`.
pub fn logo() -> std::sync::Arc<gpui::Image> {
    static LOGO: std::sync::OnceLock<std::sync::Arc<gpui::Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        std::sync::Arc::new(gpui::Image::from_bytes(
            gpui::ImageFormat::Png,
            ICON_PNG.to_vec(),
        ))
    })
    .clone()
}
