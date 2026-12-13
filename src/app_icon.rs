//! Shows the app icon in the OS while the app runs.
//!
//! A bundled `.app` gets its icon from the bundle (see `[package.metadata.bundle]`),
//! but `cargo run` starts a bare binary, which macOS shows with a generic icon.
//! GPUI only supports window icons on X11, so macOS is handled through AppKit.

/// Set the macOS Dock / app-switcher icon. Must run on the main thread after
/// the app has launched (i.e. inside `Application::run`).
#[cfg(target_os = "macos")]
pub fn set_dock_icon() {
    use objc2::AllocAnyThread;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(crate::brand::ICON_PNG);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        let app = NSApplication::sharedApplication(mtm);
        unsafe { app.setApplicationIconImage(Some(&image)) };
    }
}

#[cfg(not(target_os = "macos"))]
pub fn set_dock_icon() {}

/// Window icon for X11 (`WindowOptions::icon`); GPUI ignores it elsewhere.
#[cfg(target_os = "linux")]
pub fn set_window_icon(options: &mut gpui::WindowOptions) {
    options.icon =
        image::load_from_memory_with_format(crate::brand::ICON_PNG, image::ImageFormat::Png)
            .ok()
            .map(|img| std::sync::Arc::new(img.into_rgba8()));
}

#[cfg(not(target_os = "linux"))]
pub fn set_window_icon(_options: &mut gpui::WindowOptions) {}
