//! Small bridges to the host OS for a native look: the user's accent color,
//! Finder's file icons, and the standard About panel. Everything degrades to
//! `None` / no-op off macOS, where the UI falls back to its own defaults.

use std::sync::Arc;

/// The macOS accent color (System Settings › Appearance) as 0xRRGGBB.
#[cfg(target_os = "macos")]
pub fn accent_color() -> Option<u32> {
    use objc2_app_kit::{NSColor, NSColorSpace};

    let color =
        NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let channel = |v: f64| (v.clamp(0., 1.) * 255.).round() as u32;
    Some(
        channel(color.redComponent()) << 16
            | channel(color.greenComponent()) << 8
            | channel(color.blueComponent()),
    )
}

#[cfg(not(target_os = "macos"))]
pub fn accent_color() -> Option<u32> {
    None
}

/// Finder's icon for a folder, or for a file with this extension.
/// Rendered once per kind and cached; must be called on the main thread.
#[cfg(target_os = "macos")]
pub fn file_icon(name: &str, is_dir: bool) -> Option<Arc<gpui::Image>> {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<String, Option<Arc<gpui::Image>>>> = RefCell::default();
    }
    let key = if is_dir {
        "public.folder".to_string()
    } else {
        match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() && !ext.is_empty() => ext.to_ascii_lowercase(),
            _ => "public.data".to_string(),
        }
    };
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(key)
            .or_insert_with_key(|key| {
                use objc2_app_kit::NSWorkspace;
                use objc2_foundation::NSString;
                // `iconForContentType` needs a UTType; this older call takes a
                // plain extension or type id and still returns Finder's icons.
                #[allow(deprecated)]
                let icon = NSWorkspace::sharedWorkspace().iconForFileType(&NSString::from_str(key));
                render_png(&icon, 64)
                    .map(|png| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
            })
            .clone()
    })
}

#[cfg(not(target_os = "macos"))]
pub fn file_icon(_name: &str, _is_dir: bool) -> Option<Arc<gpui::Image>> {
    None
}

/// A named system image (e.g. `"NSNetwork"`, `"NSComputer"`), cached.
#[cfg(target_os = "macos")]
pub fn named_icon(name: &'static str) -> Option<Arc<gpui::Image>> {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<&'static str, Option<Arc<gpui::Image>>>> = RefCell::default();
    }
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry(name)
            .or_insert_with(|| {
                use objc2_app_kit::NSImage;
                use objc2_foundation::NSString;
                let image = NSImage::imageNamed(&NSString::from_str(name))?;
                render_png(&image, 64)
                    .map(|png| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
            })
            .clone()
    })
}

#[cfg(not(target_os = "macos"))]
pub fn named_icon(_name: &'static str) -> Option<Arc<gpui::Image>> {
    None
}

/// A rendered icon, or `None` if the system couldn't provide it.
#[cfg(target_os = "macos")]
type CachedImage = Option<Arc<gpui::Image>>;

/// An SF Symbol (e.g. `"cloud"`) drawn in `rgb` (0xRRGGBB) with hierarchical
/// shading, as in Finder's sidebar. Cached per symbol and colour.
#[cfg(target_os = "macos")]
pub fn symbol_icon(name: &'static str, rgb: u32) -> Option<Arc<gpui::Image>> {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<(&'static str, u32), CachedImage>> = RefCell::default();
    }
    CACHE.with(|cache| {
        cache
            .borrow_mut()
            .entry((name, rgb))
            .or_insert_with(|| {
                use objc2_app_kit::{
                    NSColor, NSFontWeightRegular, NSImage, NSImageSymbolConfiguration,
                };
                use objc2_foundation::NSString;

                let symbol = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                    &NSString::from_str(name),
                    None,
                )?;
                let channel = |shift: u32| f64::from((rgb >> shift) & 0xff) / 255.;
                let color = NSColor::colorWithSRGBRed_green_blue_alpha(
                    channel(16),
                    channel(8),
                    channel(0),
                    1.,
                );
                // SAFETY: reading an AppKit constant.
                let weight = unsafe { NSFontWeightRegular };
                let config =
                    NSImageSymbolConfiguration::configurationWithPointSize_weight(48., weight)
                        .configurationByApplyingConfiguration(
                            &NSImageSymbolConfiguration::configurationWithHierarchicalColor(&color),
                        );
                let image = symbol.imageWithSymbolConfiguration(&config)?;
                render_png(&image, 64)
                    .map(|png| Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, png)))
            })
            .clone()
    })
}

#[cfg(not(target_os = "macos"))]
pub fn symbol_icon(_name: &'static str, _rgb: u32) -> Option<Arc<gpui::Image>> {
    None
}

/// Draw an `NSImage` into a `px`×`px` RGBA bitmap and encode it as PNG.
#[cfg(target_os = "macos")]
fn render_png(image: &objc2_app_kit::NSImage, px: isize) -> Option<Vec<u8>> {
    use objc2::AllocAnyThread;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSDeviceRGBColorSpace, NSGraphicsContext,
    };
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize};

    // SAFETY: a null `planes` pointer asks AppKit to allocate the buffer;
    // the numbers describe a plain 8-bit RGBA bitmap.
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            px,
            px,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    let previous = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    // Fit the image inside the square, keeping its proportions (symbols are
    // rarely square), and centre it.
    let side = px as f64;
    let size = image.size();
    let scale = if size.width > 0. && size.height > 0. {
        (side / size.width).min(side / size.height)
    } else {
        1.
    };
    let (w, h) = (size.width * scale, size.height * scale);
    image.drawInRect(NSRect::new(
        NSPoint::new((side - w) / 2., (side - h) / 2.),
        NSSize::new(w, h),
    ));
    ctx.flushGraphics();
    NSGraphicsContext::setCurrentContext(previous.as_deref());
    // SAFETY: an empty property dictionary is valid for PNG encoding.
    let data = unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())
    }?;
    Some(data.to_vec())
}

/// Show the standard macOS About panel with the app's name, version and icon.
#[cfg(target_os = "macos")]
pub fn show_about() {
    use objc2::MainThreadMarker;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSAboutPanelOptionApplicationName, NSAboutPanelOptionApplicationVersion, NSApplication,
    };
    use objc2_foundation::{NSDictionary, NSString};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let name = NSString::from_str(crate::brand::APP_NAME);
    let version = NSString::from_str(env!("CARGO_PKG_VERSION"));
    // SAFETY: the keys are AppKit's About-panel option constants and both values are strings.
    unsafe {
        let options = NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                NSAboutPanelOptionApplicationName,
                NSAboutPanelOptionApplicationVersion,
            ],
            &[&*name as &AnyObject, &*version as &AnyObject],
        );
        let app = NSApplication::sharedApplication(mtm);
        app.orderFrontStandardAboutPanelWithOptions(&options);
        app.activate();
    }
}

#[cfg(not(target_os = "macos"))]
pub fn show_about() {}
