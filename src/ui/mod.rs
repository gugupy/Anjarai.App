pub mod backend_picker;
pub mod browser;
pub mod connection_form;
pub mod home;
pub mod menus;
pub mod sidebar;
pub mod text_input;
pub mod theme;
pub mod workspace;

use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, MouseButton, SharedString, Stateful, Window, div,
    img, prelude::*, px,
};

use crate::storage::BackendKind;

/// The icon for a backend, `size` points square. On macOS it is an SF Symbol
/// in the accent colour, like Finder's sidebar: a drive for local folders, a
/// box for S3 buckets, a cloud for Google Cloud Storage, a server rack for
/// an Azure container, a person for a signed-in Microsoft account. (Provider logos are licensed for diagrams and docs, not app UI.)
/// Falls back to the system Computer / Network icons, then to the emoji.
pub fn backend_icon(kind: BackendKind, size: f32) -> AnyElement {
    let symbol = match kind {
        BackendKind::Fs => "internaldrive",
        BackendKind::S3 => "shippingbox",
        BackendKind::Gcs => "cloud",
        BackendKind::Azblob => "server.rack",
        // A signed-in account rather than one container.
        BackendKind::AzureAccount => "person.crop.circle.badge.checkmark",
    };
    let icon = crate::system::symbol_icon(symbol, rgb_of(theme::blue())).or_else(|| {
        crate::system::named_icon(if kind == BackendKind::Fs {
            "NSComputer"
        } else {
            "NSNetwork"
        })
    });
    match icon {
        Some(icon) => img(icon).size(px(size)).flex_none().into_any_element(),
        None => div()
            .w(px(size))
            .flex_none()
            .text_size(px(size * 0.8))
            .child(kind.icon())
            .into_any_element(),
    }
}

/// A native-style push button. Disabled buttons render dimmed and ignore clicks.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .px_2p5()
        .py_0p5()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::control_border())
        .bg(theme::control())
        .text_size(px(13.))
        .child(label.into())
        // Buttons may sit in a draggable toolbar: a press must not move the window.
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    if enabled {
        base.text_color(theme::text())
            .active(|s| s.bg(theme::surface1()))
            .on_click(on_click)
    } else {
        base.text_color(theme::overlay0())
    }
}

/// The default (accent-colored) push button, e.g. "Save".
pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .px_2p5()
        .py_0p5()
        .rounded(px(6.))
        .border_1()
        .border_color(theme::blue())
        .text_size(px(13.))
        .bg(theme::blue())
        .text_color(theme::on_accent())
        .active(|s| s.opacity(0.85))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(on_click)
        .child(label.into())
}

/// A borderless toolbar button, like those in Finder's unified toolbar:
/// no fill until hovered.
pub fn tool_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .h(px(28.))
        .px_2()
        .flex()
        .items_center()
        .rounded(px(6.))
        .text_size(px(13.))
        .child(label.into())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    if enabled {
        base.text_color(theme::subtext())
            .hover(|s| s.bg(theme::surface0()).text_color(theme::text()))
            .active(|s| s.bg(theme::surface1()))
            .on_click(on_click)
    } else {
        base.text_color(theme::overlay0())
    }
}

/// A square, borderless toolbar button showing an SF Symbol (e.g.
/// `"arrow.clockwise"`), dimmed like `tool_button` text and full strength on
/// hover. Off macOS, or if the symbol is missing, it shows `fallback` text.
pub fn icon_tool_button(
    id: impl Into<ElementId>,
    symbol: &'static str,
    fallback: &'static str,
    enabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    icon_button(id, symbol, fallback, enabled, 28., on_click)
}

/// Like [`icon_tool_button`] but `size` px square (the symbol is ~60% of it),
/// for tight spots such as sidebar rows.
pub fn icon_button(
    id: impl Into<ElementId>,
    symbol: &'static str,
    fallback: &'static str,
    enabled: bool,
    size: f32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let id = id.into();
    let group: SharedString = format!("icon-tool-{id}").into();
    // Draw the symbol in the full text colour and dim it with opacity, so
    // hover can brighten it like the text buttons.
    let dim = if enabled {
        theme::subtext().a
    } else {
        theme::overlay0().a
    };
    let content = match crate::system::symbol_icon(symbol, rgb_of(theme::text())) {
        Some(icon) => img(icon)
            .size(px((size * 0.6).round()))
            .opacity(dim)
            .when(enabled, |i| i.group_hover(group.clone(), |s| s.opacity(1.)))
            .into_any_element(),
        None => div()
            .text_size(px((size * 0.54).round()))
            .child(fallback)
            .into_any_element(),
    };
    tool_button(id, "", enabled, on_click)
        .group(group)
        .size(px(size))
        .justify_center()
        .px_0()
        .child(content)
}

/// An opaque colour as 0xRRGGBB (alpha ignored).
fn rgb_of(c: gpui::Rgba) -> u32 {
    [c.r, c.g, c.b].iter().fold(0u32, |acc, v| {
        (acc << 8) | (v.clamp(0., 1.) * 255.).round() as u32
    })
}

/// Set while the mouse is pressed on a drag region and hasn't moved yet.
static DRAG_PENDING: AtomicBool = AtomicBool::new(false);

/// Make `el` behave like a title bar: dragging it moves the window, and a
/// double-click zooms or minimizes it (per the user's macOS setting).
/// Controls inside should stop propagation of mouse-down (as `button` does).
pub fn drag_region(el: Div) -> Div {
    el.on_mouse_down(MouseButton::Left, |ev, window, _| {
        if ev.click_count == 2 {
            DRAG_PENDING.store(false, Ordering::Relaxed);
            window.titlebar_double_click();
        } else {
            DRAG_PENDING.store(true, Ordering::Relaxed);
        }
    })
    .on_mouse_up(MouseButton::Left, |_, _, _| {
        DRAG_PENDING.store(false, Ordering::Relaxed)
    })
    .on_mouse_move(|ev, window, _| {
        if ev.pressed_button == Some(MouseButton::Left)
            && DRAG_PENDING.swap(false, Ordering::Relaxed)
        {
            window.start_window_move();
        }
    })
}

/// Height of the unified title bar / toolbar strip.
pub const TOOLBAR_H: f32 = 52.;

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

/// Human-friendly relative time, e.g. "just now", "5 min ago", "3 days ago".
pub fn time_ago(then: u64, now: u64) -> String {
    let secs = now.saturating_sub(then);
    match secs {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        86_400..172_800 => "yesterday".into(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// "Modified" column text: relative within a week ("5 min ago"), then a date ("12 Dec 2025", UTC).
pub fn format_modified(secs: i64, now: u64) -> String {
    const WEEK: u64 = 7 * 86_400;
    let then = u64::try_from(secs).unwrap_or(0);
    if now.saturating_sub(then) < WEEK {
        return time_ago(then, now);
    }
    opendal::raw::Timestamp::from_second(secs)
        .map(|t| t.into_inner().strftime("%-d %b %Y").to_string())
        .unwrap_or_default()
}

/// Full date and time for the details pane, e.g. "13 Dec 2026 at 02:26 UTC".
pub fn format_date_time(secs: i64) -> String {
    opendal::raw::Timestamp::from_second(secs)
        .map(|t| {
            t.into_inner()
                .strftime("%-d %b %Y at %H:%M UTC")
                .to_string()
        })
        .unwrap_or_default()
}

/// Friendly file kind from the name, like Finder's "Kind" column.
/// Listings don't carry content types, so this goes by extension.
pub fn kind_label(name: &str, is_dir: bool) -> String {
    if is_dir {
        return "Folder".into();
    }
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return "File".into();
    };
    if stem.is_empty() {
        return "File".into(); // dotfiles like .zshrc
    }
    let ext = ext.to_ascii_lowercase();
    let kind = match ext.as_str() {
        "pdf" => "PDF",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "heic" | "bmp" | "tiff" | "svg"
        | "ico" => "Image",
        "mp4" | "mov" | "mkv" | "webm" | "avi" => "Video",
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" => "Audio",
        "txt" | "log" => "Text",
        "md" | "markdown" => "Markdown",
        "csv" | "tsv" => "CSV",
        "json" | "jsonl" | "ndjson" => "JSON",
        "xml" => "XML",
        "yaml" | "yml" => "YAML",
        "toml" => "TOML",
        "html" | "htm" => "HTML",
        "parquet" => "Parquet",
        "avro" => "Avro",
        "orc" => "ORC",
        "zip" | "gz" | "tgz" | "tar" | "bz2" | "xz" | "zst" | "7z" | "rar" => "Archive",
        "dmg" | "iso" | "img" => "Disk image",
        "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "go" | "java" | "c" | "h" | "cpp" | "rb"
        | "swift" | "kt" | "sh" | "sql" => "Source code",
        "doc" | "docx" | "odt" | "rtf" => "Document",
        "xls" | "xlsx" | "ods" => "Spreadsheet",
        "ppt" | "pptx" | "odp" => "Presentation",
        _ => return format!("{} file", ext.to_ascii_uppercase()),
    };
    kind.into()
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    #[test]
    fn relative_times() {
        use super::time_ago;
        assert_eq!(time_ago(100, 130), "just now");
        assert_eq!(time_ago(0, 300), "5 min ago");
        assert_eq!(time_ago(0, 7200), "2 h ago");
        assert_eq!(time_ago(0, 100_000), "yesterday");
        assert_eq!(time_ago(0, 3 * 86_400), "3 days ago");
        assert_eq!(time_ago(500, 100), "just now", "clock skew is not negative");
    }

    #[test]
    fn kinds() {
        use super::kind_label;
        assert_eq!(kind_label("docs", true), "Folder");
        assert_eq!(kind_label("report.PDF", false), "PDF");
        assert_eq!(kind_label("events-000.parquet", false), "Parquet");
        assert_eq!(kind_label("hero@2x.webp", false), "Image");
        assert_eq!(kind_label("sample.bin", false), "BIN file");
        assert_eq!(kind_label("Makefile", false), "File");
        assert_eq!(kind_label(".zshrc", false), "File");
    }

    #[test]
    fn modified_text() {
        use super::format_modified;
        let now = 1_765_532_400; // 2025-12-12 09:40 UTC
        assert_eq!(format_modified(now as i64 - 300, now), "5 min ago");
        assert_eq!(format_modified(now as i64 - 3 * 86_400, now), "3 days ago");
        assert_eq!(format_modified(1_735_689_600, now), "1 Jan 2025");
    }

    #[test]
    fn sizes() {
        assert_eq!(super::format_size(0), "0 B");
        assert_eq!(super::format_size(1023), "1023 B");
        assert_eq!(super::format_size(1536), "1.5 KB");
        assert_eq!(super::format_size(5 * 1024 * 1024), "5.0 MB");
    }
}
