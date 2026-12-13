//! Root view: sidebar + main area (home page or a connection's browser),
//! plus the "new connection" modal.

use std::path::PathBuf;
use std::time::Duration;

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, FontWeight, KeyBinding, PromptLevel,
    SharedString, Subscription, Window, actions, div, img, prelude::*, px,
};
use uuid::Uuid;

use super::browser::{Browser, BrowserEvent};
use super::connection_form::{ConnectionForm, FormEvent};
use super::theme::{self, ThemeMode};
use super::{TOOLBAR_H, drag_region, home, menus, now_unix, tool_button};
use crate::brand;
use crate::storage::config::RecentLocation;
use crate::storage::detect::{self, Detected};
use crate::storage::{self, BackendKind, Connection, config, secrets};

actions!(
    workspace,
    [
        GoHome,
        NewConnection,
        CloseWindow,
        Minimize,
        Zoom,
        UseSystemTheme,
        UseLightTheme,
        UseDarkTheme
    ]
);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("Workspace");
    cx.bind_keys([
        KeyBinding::new("cmd-shift-h", GoHome, ctx),
        KeyBinding::new("cmd-n", NewConnection, ctx),
        KeyBinding::new("cmd-w", CloseWindow, ctx),
        KeyBinding::new("cmd-m", Minimize, ctx),
    ]);
}

pub struct Workspace {
    connections: Vec<Connection>,
    recent: Vec<RecentLocation>,
    theme: ThemeMode,
    /// Local emulators found by the last probe.
    detected: Vec<Detected>,
    /// "Not now" on a detection prompt: hidden until restart.
    snoozed: Vec<BackendKind>,
    /// "Don't ask again" on a detection prompt: persisted.
    hidden_detections: Vec<BackendKind>,
    config_path: Option<PathBuf>,
    active: Option<Uuid>,
    /// `None` means the home page is shown.
    browser: Option<(Entity<Browser>, Subscription)>,
    form: Option<(Entity<ConnectionForm>, Subscription)>,
    error: Option<SharedString>,
    focus_handle: FocusHandle,
    _appearance_sub: Subscription,
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config_path = config::default_path();
        let (settings, error) = match config_path.as_deref().map(config::load) {
            Some(Ok(s)) => (s, None),
            Some(Err(e)) => (
                config::Settings::default(),
                Some(format!("Failed to load connections: {e:#}").into()),
            ),
            None => (
                config::Settings::default(),
                Some("No config directory available; connections won't be saved".into()),
            ),
        };
        // Re-resolve the palette when macOS switches light/dark (matters in System mode).
        let appearance_sub = cx.observe_window_appearance(window, |this, window, cx| {
            this.apply_theme(window, cx);
        });
        let mut this = Self {
            connections: settings.connections,
            recent: settings.recent,
            theme: settings.theme,
            detected: Vec::new(),
            snoozed: Vec::new(),
            hidden_detections: settings.hidden_detections,
            _appearance_sub: appearance_sub,
            config_path,
            active: None,
            browser: None,
            form: None,
            error,
            focus_handle: cx.focus_handle(),
        };
        this.apply_theme(window, cx);
        window.focus(&this.focus_handle, cx);
        this.detect_emulators(cx);
        this
    }

    /// Probe for local emulators in the background; updates the home-page offers.
    fn detect_emulators(&mut self, cx: &mut Context<Self>) {
        let probe = cx
            .background_executor()
            .spawn(async { detect::detect_all(Duration::from_millis(300)) });
        cx.spawn(async move |this, cx| {
            let found = probe.await;
            this.update(cx, |this, cx| {
                if this.detected != found {
                    this.detected = found;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Emulators to offer on the home page: not dismissed, and not already
    /// covered by a saved connection of the same backend pointing at them.
    fn detection_offers(&self) -> Vec<&Detected> {
        self.detected
            .iter()
            .filter(|d| !self.snoozed.contains(&d.backend))
            .filter(|d| !self.hidden_detections.contains(&d.backend))
            .filter(|d| {
                !self.connections.iter().any(|c| {
                    c.kind == d.backend
                        && c.options
                            .get("endpoint")
                            .is_some_and(|e| detect::endpoint_matches(e, d.addr))
                })
            })
            .collect()
    }

    pub(super) fn add_detected(
        &mut self,
        backend: BackendKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(d) = self.detected.iter().find(|d| d.backend == backend).cloned() else {
            return;
        };
        self.open_form(d.backend, window, cx);
        if let Some((form, _)) = &self.form {
            form.update(cx, |form, cx| {
                form.prefill(
                    &format!("{} (local)", d.product),
                    &d.prefill,
                    d.focus,
                    window,
                    cx,
                )
            });
        }
    }

    pub(super) fn snooze_detection(&mut self, backend: BackendKind, cx: &mut Context<Self>) {
        self.snoozed.push(backend);
        cx.notify();
    }

    pub(super) fn hide_detection(&mut self, backend: BackendKind, cx: &mut Context<Self>) {
        if !self.hidden_detections.contains(&backend) {
            self.hidden_detections.push(backend);
            self.persist();
        }
        cx.notify();
    }

    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        theme::set_dark(self.theme.is_dark(window.appearance()));
        // The accent can change in System Settings along with the appearance.
        if let Some(accent) = crate::system::accent_color() {
            theme::set_accent(accent);
        }
        menus::set(cx, self.theme);
        // Child views (browser, form, inputs) read the palette when they render,
        // so redraw the whole window rather than just this view.
        window.refresh();
        cx.notify();
    }

    fn set_theme(&mut self, mode: ThemeMode, window: &mut Window, cx: &mut Context<Self>) {
        if self.theme != mode {
            self.theme = mode;
            self.persist();
            self.apply_theme(window, cx);
        }
    }

    fn persist(&mut self) {
        let settings = config::Settings {
            theme: self.theme,
            connections: self.connections.clone(),
            recent: self.recent.clone(),
            hidden_detections: self.hidden_detections.clone(),
            ..Default::default()
        };
        if let Some(path) = &self.config_path
            && let Err(e) = config::save(path, &settings)
        {
            self.error = Some(format!("Failed to save connections: {e:#}").into());
        }
    }

    /// Open connection `id` at folder `path` (`""` = root).
    pub(super) fn activate(
        &mut self,
        id: Uuid,
        path: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(conn) = self.connections.iter().find(|c| c.id == id) else {
            return;
        };
        let (title, subtitle): (SharedString, SharedString) =
            (conn.name.clone().into(), conn.subtitle().into());
        match storage::build_operator(conn) {
            Ok(op) => {
                self.error = None;
                self.active = Some(id);
                let browser = cx.new(|cx| Browser::new(op, path, title, subtitle, cx));
                let sub = cx.subscribe(&browser, move |this, _, event: &BrowserEvent, cx| {
                    let BrowserEvent::Navigated(path) = event;
                    config::record_recent(&mut this.recent, id, path, now_unix());
                    this.persist();
                    cx.notify();
                });
                window.focus(&browser.focus_handle(cx), cx);
                self.browser = Some((browser, sub));
            }
            Err(e) => {
                self.active = None;
                self.browser = None;
                self.error = Some(format!("Cannot open “{}”: {e:#}", conn.name).into());
            }
        }
        cx.notify();
    }

    pub(super) fn go_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active = None;
        self.browser = None;
        self.error = None;
        window.focus(&self.focus_handle, cx);
        self.detect_emulators(cx);
        cx.notify();
    }

    fn on_go_home(&mut self, _: &GoHome, window: &mut Window, cx: &mut Context<Self>) {
        self.go_home(window, cx);
    }

    fn on_close_window(&mut self, _: &CloseWindow, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn on_minimize(&mut self, _: &Minimize, window: &mut Window, _: &mut Context<Self>) {
        window.minimize_window();
    }

    fn on_zoom(&mut self, _: &Zoom, window: &mut Window, _: &mut Context<Self>) {
        window.zoom_window();
    }

    fn on_new_connection(
        &mut self,
        _: &NewConnection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.form.is_none() {
            self.open_form(BackendKind::ALL[0], window, cx);
        }
    }

    pub(super) fn open_form(
        &mut self,
        kind: BackendKind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = cx.new(|cx| ConnectionForm::new(kind, window, cx));
        let sub = cx.subscribe_in(&form, window, |this, _, event, window, cx| {
            match event {
                FormEvent::Saved {
                    connection,
                    secrets: secret_values,
                } => {
                    for (key, value) in secret_values {
                        if let Err(e) = secrets::set(connection.id, key, value) {
                            this.error =
                                Some(format!("Failed to store secret in keychain: {e:#}").into());
                            cx.notify();
                            return;
                        }
                    }
                    let id = connection.id;
                    this.connections.push(connection.clone());
                    this.persist();
                    this.form = None;
                    this.activate(id, String::new(), window, cx);
                }
                FormEvent::Cancelled => this.form = None,
            }
            cx.notify();
        });
        window.focus(&form.focus_handle(cx), cx);
        self.form = Some((form, sub));
        cx.notify();
    }

    fn remove(&mut self, id: Uuid, window: &mut Window, cx: &mut Context<Self>) {
        let Some(conn) = self.connections.iter().find(|c| c.id == id).cloned() else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Remove connection “{}”?", conn.name),
            Some("Only the saved connection is removed; no files are deleted."),
            &["Remove", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            this.update_in(cx, |this, _window, cx| {
                for f in conn.kind.fields().iter().filter(|f| f.secret) {
                    let _ = secrets::delete(conn.id, f.key);
                }
                this.connections.retain(|c| c.id != id);
                this.recent.retain(|r| r.connection != id);
                this.persist();
                if this.active == Some(id) {
                    this.active = None;
                    this.browser = None;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A source-list sidebar, as in Finder: translucent over the window blur,
    /// with the traffic lights in its top strip.
    fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on_home = self.browser.is_none();
        div()
            .w(px(220.))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::sidebar())
            .border_r_1()
            .border_color(theme::separator())
            .child(drag_region(div().h(px(TOOLBAR_H)).flex_none()))
            .child(
                div().px_2().child(
                    sidebar_row("nav-home", on_home)
                        .on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx)))
                        .child(img(brand::logo()).size(px(16.)).flex_none())
                        .child(div().flex_1().child("Home")),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .pl_4()
                    .pr_2()
                    .pt_4()
                    .pb_1()
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::overlay0())
                            .child("Connections"),
                    )
                    .child(
                        tool_button(
                            "add",
                            "+",
                            true,
                            cx.listener(|this, _, window, cx| {
                                this.open_form(BackendKind::ALL[0], window, cx)
                            }),
                        )
                        .h(px(20.))
                        .px_1p5(),
                    ),
            )
            .child(
                div()
                    .id("connections")
                    .flex_1()
                    .overflow_y_scroll()
                    .px_2()
                    .children(self.connections.iter().enumerate().map(|(i, conn)| {
                        let id = conn.id;
                        let icon = if conn.kind == BackendKind::Fs {
                            crate::system::named_icon("NSComputer")
                        } else {
                            crate::system::named_icon("NSNetwork")
                        };
                        sidebar_row(("conn", i), self.active == Some(id))
                            .group("conn")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.activate(id, String::new(), window, cx)
                            }))
                            .child(match icon {
                                Some(icon) => {
                                    img(icon).size(px(16.)).flex_none().into_any_element()
                                }
                                None => div().w(px(16.)).flex_none().into_any_element(),
                            })
                            .child(div().flex_1().min_w_0().truncate().child(conn.name.clone()))
                            .child(
                                div()
                                    .id(("remove", i))
                                    .invisible()
                                    .group_hover("conn", |s| s.visible())
                                    .px_1()
                                    .rounded_sm()
                                    .text_color(theme::overlay0())
                                    .hover(|s| s.text_color(theme::red()))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.remove(id, window, cx)
                                    }))
                                    .child("×"),
                            )
                    })),
            )
    }

    /// The title bar over the home page: a draggable strip with the title.
    fn render_home_toolbar(&self) -> impl IntoElement {
        drag_region(div())
            .h(px(TOOLBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .px_4()
            .border_b_1()
            .border_color(theme::separator())
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::text())
                    .child("Home"),
            )
    }

    fn render_main(&self, cx: &mut Context<Self>) -> impl IntoElement {
        // Opaque content area; only the sidebar lets the window blur through.
        let main = div()
            .flex_1()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme::base())
            .when(self.browser.is_none(), |el| {
                el.child(self.render_home_toolbar())
            });
        let main = match &self.error {
            Some(err) => main.child(
                div()
                    .px_3()
                    .py_2()
                    .bg(theme::error_bg())
                    .text_size(px(12.))
                    .text_color(theme::red())
                    .child(err.clone()),
            ),
            None => main,
        };
        match &self.browser {
            Some((browser, _)) => main.child(browser.clone()),
            None => main.child(home::render(
                &self.connections,
                &self.recent,
                &self.detection_offers(),
                cx,
            )),
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Workspace")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::on_go_home))
            .on_action(cx.listener(Self::on_new_connection))
            .on_action(cx.listener(Self::on_close_window))
            .on_action(cx.listener(Self::on_minimize))
            .on_action(cx.listener(Self::on_zoom))
            .on_action(cx.listener(|this, _: &UseSystemTheme, window, cx| {
                this.set_theme(ThemeMode::System, window, cx)
            }))
            .on_action(cx.listener(|this, _: &UseLightTheme, window, cx| {
                this.set_theme(ThemeMode::Light, window, cx)
            }))
            .on_action(cx.listener(|this, _: &UseDarkTheme, window, cx| {
                this.set_theme(ThemeMode::Dark, window, cx)
            }))
            .relative()
            .flex()
            .size_full()
            .text_color(theme::text())
            .child(self.render_sidebar(cx))
            .child(self.render_main(cx))
            .when_some(self.form.as_ref(), |el, (form, _)| {
                el.child(
                    div()
                        .id("modal-backdrop")
                        .occlude()
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme::modal_backdrop())
                        .child(form.clone()),
                )
            })
    }
}

/// A sidebar row (Home, a connection): 28px, rounded, grey fill when selected.
fn sidebar_row(id: impl Into<gpui::ElementId>, selected: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(theme::text())
        .when(selected, |d| d.bg(theme::surface1()))
        .when(!selected, |d| d.hover(|s| s.bg(theme::surface0())))
}
