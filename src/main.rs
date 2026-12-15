// Windows release builds are GUI apps: no console window next to the app.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app_icon;
mod brand;
mod runtime;
mod storage;
mod system;
mod ui;

use gpui::{
    App, AppContext, Bounds, Focusable, QuitMode, TaskExt, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, point, px, size,
};
use gpui_platform::application;

use ui::workspace::Workspace;

fn main() {
    application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            app_icon::set_dock_icon();
            runtime::init(cx);
            ui::text_input::bind_keys(cx);
            ui::browser::bind_keys(cx);
            ui::backend_picker::bind_keys(cx);
            ui::workspace::bind_keys(cx);
            ui::menus::init(cx);
            if let Some(accent) = system::accent_color() {
                ui::theme::set_accent(accent);
            }

            let bounds = Bounds::centered(None, size(px(1100.0), px(700.0)), cx);
            let mut options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // Native unified look: content runs under a transparent title bar,
                // the traffic lights sit inside the sidebar, and the window is
                // blurred so the translucent sidebar picks up the desktop (vibrancy).
                titlebar: Some(TitlebarOptions {
                    title: Some(brand::APP_NAME.into()),
                    appears_transparent: true,
                    traffic_light_position: Some(point(px(18.), px(18.))),
                }),
                window_background: WindowBackgroundAppearance::Blurred,
                window_min_size: Some(size(px(720.), px(420.))),
                app_id: Some(brand::APP_ID.into()),
                ..Default::default()
            };
            app_icon::set_window_icon(&mut options);
            cx.open_window(options, |window, cx| {
                let ws = cx.new(|cx| Workspace::new(window, cx));
                if window.focused(cx).is_none() {
                    window.focus(&ws.focus_handle(cx), cx);
                }
                ws
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
