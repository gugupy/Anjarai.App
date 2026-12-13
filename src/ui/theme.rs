//! Colors for the dark and light themes, modelled on macOS's own system colors
//! (window backgrounds, label colors, separators) so the app feels native.
//! The accent follows the user's macOS accent color when it can be read.
//!
//! The active palette is a process-wide flag so render code can call
//! `theme::text()` etc. without threading a context through. Change it with
//! [`set_dark`] and then refresh the window.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use gpui::{Rgba, WindowAppearance, rgb, rgba};
use serde::{Deserialize, Serialize};

static DARK: AtomicBool = AtomicBool::new(true);
/// System accent color as 0xRRGGBB, or `NO_ACCENT` to use the default blue.
static ACCENT: AtomicU32 = AtomicU32::new(NO_ACCENT);
const NO_ACCENT: u32 = u32::MAX;

/// User preference, persisted in the config file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    /// Follow the OS light/dark appearance.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn is_dark(self, appearance: WindowAppearance) -> bool {
        match self {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => matches!(
                appearance,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
        }
    }
}

pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

/// Use the system accent color (0xRRGGBB) for selection and primary buttons.
pub fn set_accent(rgb: u32) {
    ACCENT.store(rgb & 0xff_ffff, Ordering::Relaxed);
}

fn pick(dark: u32, light: u32) -> Rgba {
    rgb(if DARK.load(Ordering::Relaxed) {
        dark
    } else {
        light
    })
}

fn pick_a(dark: u32, light: u32) -> Rgba {
    rgba(if DARK.load(Ordering::Relaxed) {
        dark
    } else {
        light
    })
}

// Backgrounds. `base` is the content area; `mantle` side panes; `crust` the
// path and status bars.
pub fn base() -> Rgba {
    pick(0x1e1e1e, 0xffffff)
}
pub fn mantle() -> Rgba {
    pick(0x232323, 0xf6f6f6)
}
pub fn crust() -> Rgba {
    pick(0x262626, 0xf3f3f3)
}
/// The sidebar is translucent so the window's blur (vibrancy) shows through.
pub fn sidebar() -> Rgba {
    pick_a(0x2a2a2aa6, 0xe9e9e9b8)
}
/// Hairlines between panes, under the toolbar, around controls.
pub fn separator() -> Rgba {
    pick_a(0x00000080, 0x0000001f)
}
/// Every other row in the file list, as in Finder's list view.
pub fn row_stripe() -> Rgba {
    pick_a(0xffffff08, 0x00000006)
}
/// Push-button fill and outline.
pub fn control() -> Rgba {
    pick_a(0xffffff1f, 0xffffffff)
}
pub fn control_border() -> Rgba {
    pick_a(0xffffff14, 0x00000024)
}
// Interactive surfaces: control fill / hover, and a stronger neutral selection.
pub fn surface0() -> Rgba {
    pick_a(0xffffff17, 0x0000000f)
}
pub fn surface1() -> Rgba {
    pick_a(0xffffff29, 0x0000001c)
}
// Text, from faintest to strongest (macOS tertiary, secondary, primary labels).
pub fn overlay0() -> Rgba {
    pick_a(0xffffff59, 0x00000059)
}
pub fn subtext() -> Rgba {
    pick_a(0xffffff8c, 0x0000008c)
}
pub fn text() -> Rgba {
    pick_a(0xffffffd9, 0x000000d9)
}
/// The accent: the macOS accent color if known, otherwise system blue.
pub fn blue() -> Rgba {
    match ACCENT.load(Ordering::Relaxed) {
        NO_ACCENT => pick(0x0a84ff, 0x007aff),
        accent => rgb(accent),
    }
}
pub fn red() -> Rgba {
    pick(0xff453a, 0xff3b30)
}
/// Text drawn on top of an accent-colored background.
pub fn on_accent() -> Rgba {
    rgb(0xffffff)
}
pub fn text_selection() -> Rgba {
    let mut c = blue();
    c.a = 0.35;
    c
}
pub fn error_bg() -> Rgba {
    pick_a(0xff453a26, 0xff3b301a)
}
pub fn modal_backdrop() -> Rgba {
    pick_a(0x00000080, 0x00000033)
}
