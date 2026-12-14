//! The native menu bar. Items run GPUI actions; shortcuts shown in the menus
//! come from the key bindings, so they always match the keyboard.

use gpui::{App, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, actions};

use super::browser::{DeleteSelected, Download, FocusFilter, GoUp, NewFolder, Refresh, Upload};
use super::text_input::{Copy, Cut, Paste, SelectAll};
use super::theme::ThemeMode;
use super::workspace::{
    CloseWindow, GoHome, Minimize, NewConnection, UseDarkTheme, UseLightTheme, UseSystemTheme, Zoom,
};
use crate::brand;

actions!(app, [Quit, About, Hide, HideOthers, ShowAll, OpenWebsite]);

/// App-wide actions (they work with no window focused) and their shortcuts.
pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &About, _| crate::system::show_about());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &OpenWebsite, cx| cx.open_url(brand::WEBSITE));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
    ]);
}

/// Install the menu bar; `theme` decides which Appearance item is checked.
pub fn set(cx: &mut App, theme: ThemeMode) {
    let app_name = brand::APP_NAME;
    cx.set_menus([
        Menu::new(app_name).items([
            MenuItem::action(format!("About {app_name}"), About),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action(format!("Hide {app_name}"), Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action(format!("Quit {app_name}"), Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Connection…", NewConnection),
            MenuItem::action("New Folder", NewFolder),
            MenuItem::separator(),
            MenuItem::action("Upload…", Upload),
            MenuItem::action("Download…", Download),
            MenuItem::separator(),
            MenuItem::action("Delete…", DeleteSelected),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Refresh", Refresh),
            MenuItem::action("Filter", FocusFilter),
            MenuItem::separator(),
            MenuItem::submenu(Menu::new("Appearance").items([
                MenuItem::action("System", UseSystemTheme).checked(theme == ThemeMode::System),
                MenuItem::action("Light", UseLightTheme).checked(theme == ThemeMode::Light),
                MenuItem::action("Dark", UseDarkTheme).checked(theme == ThemeMode::Dark),
            ])),
        ]),
        Menu::new("Go").items([
            MenuItem::action("Home", GoHome),
            MenuItem::action("Enclosing Folder", GoUp),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
        Menu::new("Help").items([MenuItem::action(
            format!("{} Website", app_name),
            OpenWebsite,
        )]),
    ]);
}
