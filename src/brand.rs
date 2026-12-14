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

/// Client ID of Anjarai's Microsoft Entra app registration, used for "Sign in
/// with Microsoft". It identifies the app and is not a secret. Empty until the
/// app is registered; `ANJARAI_AZURE_CLIENT_ID` overrides it (for development).
/// Registration: multi-tenant + personal accounts, platform "Mobile and
/// desktop" with redirect URI `http://localhost`, public client flows allowed.
pub const AZURE_CLIENT_ID: &str = "889bbe4a-5d2e-4a90-91be-46eec7889829";
