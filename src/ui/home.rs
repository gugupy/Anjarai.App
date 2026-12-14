//! Home page: connections, recent folders, backends to add, and shortcuts.
//!
//! Stateless: rendered by [`Workspace`] from its own data, with click handlers
//! calling back into the workspace.

use gpui::{AnyElement, Context, Div, Stateful, div, img, prelude::*, px};

use super::workspace::Workspace;
use super::{button, now_unix, primary_button, theme, time_ago};
use crate::brand;
use crate::storage::config::RecentLocation;
use crate::storage::detect::Detected;
use crate::storage::{BackendKind, Connection};

const SHORTCUTS: &[(&str, &str)] = &[
    ("⌘N", "New connection"),
    ("⌘⇧H", "Home"),
    ("↑ ↓", "Select item"),
    ("Enter", "Open folder / download file"),
    ("⌫  or  ⌘↑", "Up one folder"),
    ("⌘R", "Refresh"),
    ("⌘⌫", "Delete selected"),
    ("⌘Q", "Quit"),
];

pub fn render(
    connections: &[Connection],
    recent: &[RecentLocation],
    detected: &[&Detected],
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    let now = now_unix();
    let recent: Vec<_> = recent
        .iter()
        .filter_map(|r| {
            let conn = connections.iter().find(|c| c.id == r.connection)?;
            Some((r.clone(), conn.name.clone(), conn.kind))
        })
        .collect();

    let content = div()
        .max_w(px(900.))
        .w_full()
        .mx_auto()
        .px_8()
        .py_8()
        .flex()
        .flex_col()
        .gap_8()
        .child(header(cx))
        .when(!detected.is_empty(), |d| {
            d.child(detections_card(detected, cx))
        })
        .child(section(
            "Connections",
            Some(connections.len().to_string()),
            connections_grid(connections, cx),
        ))
        .when(!recent.is_empty(), |d| {
            d.child(section(
                "Recent folders",
                None,
                recent_list(&recent, now, cx),
            ))
        })
        .child(section("Add a backend", None, backends_grid(cx)))
        .child(section("Keyboard shortcuts", None, shortcuts()));

    div()
        .id("home")
        .size_full()
        .overflow_y_scroll()
        .child(content)
}

fn header(cx: &mut Context<Workspace>) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(img(brand::logo()).size(px(56.)).flex_none())
                .child(header_text()),
        )
        .child(primary_button(
            "home-new",
            "+ New connection",
            cx.listener(|this, _, window, cx| this.open_form(BackendKind::ALL[0], window, cx)),
        ))
}

fn header_text() -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .text_2xl()
                .text_color(theme::text())
                .child(brand::APP_NAME),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(13.))
                .child(div().text_color(theme::subtext()).child(brand::TAGLINE))
                .child(div().text_color(theme::overlay0()).child("·"))
                .child(
                    div()
                        .id("home-website")
                        .text_color(theme::blue())
                        .cursor_pointer()
                        .hover(|s| s.underline())
                        .on_click(|_, _, cx| cx.open_url(brand::WEBSITE))
                        .child(brand::WEBSITE_LABEL),
                ),
        )
}

/// Small text button used in the compact detection rows.
fn mini_button(
    id: (&'static str, usize),
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    let base = div()
        .id(id)
        .px_2()
        .py_0p5()
        .rounded_md()
        .text_size(px(12.))
        .cursor_pointer()
        .on_click(on_click)
        .child(label);
    if primary {
        base.bg(theme::blue())
            .text_color(theme::on_accent())
            .hover(|s| s.opacity(0.85))
    } else {
        base.text_color(theme::subtext())
            .hover(|s| s.bg(theme::surface0()).text_color(theme::text()))
    }
}

/// One compact card listing every detected local emulator, one row each.
fn detections_card(
    detected: &[&Detected],
    cx: &mut Context<Workspace>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(theme::surface1())
        .bg(theme::mantle())
        .overflow_hidden()
        .child(
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_size(px(11.))
                .text_color(theme::overlay0())
                .child("LOCAL EMULATORS DETECTED"),
        )
        .children(detected.iter().enumerate().map(|(ix, d)| {
            let backend = d.backend;
            let mut detail = format!("{} · {}", backend.label(), d.addr);
            if let Some(note) = &d.note {
                detail.push_str(" · ");
                detail.push_str(note);
            }
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py_1p5()
                .border_t_1()
                .border_color(theme::surface0())
                .child(super::backend_icon(backend, 18.))
                .child(
                    div()
                        .flex_none()
                        .text_size(px(13.))
                        .text_color(theme::text())
                        .child(d.title()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::overlay0())
                        .child(detail),
                )
                .child(mini_button(
                    ("detect-add", ix),
                    "Add",
                    true,
                    cx.listener(move |this, _, window, cx| this.add_detected(backend, window, cx)),
                ))
                .child(mini_button(
                    ("detect-later", ix),
                    "Not now",
                    false,
                    cx.listener(move |this, _, _, cx| this.snooze_detection(backend, cx)),
                ))
                .child(mini_button(
                    ("detect-never", ix),
                    "Never",
                    false,
                    cx.listener(move |this, _, _, cx| this.hide_detection(backend, cx)),
                ))
        }))
}

fn section(title: &'static str, badge: Option<String>, body: AnyElement) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::overlay0())
                        .child(title.to_uppercase()),
                )
                .when_some(badge, |d, b| {
                    d.child(
                        div()
                            .px_1p5()
                            .rounded_sm()
                            .bg(theme::surface0())
                            .text_size(px(11.))
                            .text_color(theme::subtext())
                            .child(b),
                    )
                }),
        )
        .child(body)
}

/// Common look for clickable cards.
fn card(id: impl Into<gpui::ElementId>) -> Stateful<Div> {
    div()
        .id(id)
        .w(px(270.))
        .p_4()
        .flex()
        .flex_col()
        .gap_2()
        .rounded_lg()
        .border_1()
        .border_color(theme::surface0())
        .bg(theme::mantle())
        .cursor_pointer()
        .hover(|s| s.border_color(theme::blue()))
}

fn pill(text: &'static str) -> impl IntoElement {
    div()
        .px_1p5()
        .rounded_sm()
        .bg(theme::surface0())
        .text_size(px(11.))
        .text_color(theme::subtext())
        .child(text)
}

fn connections_grid(connections: &[Connection], cx: &mut Context<Workspace>) -> AnyElement {
    if connections.is_empty() {
        return div()
            .p_6()
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .rounded_lg()
            .border_1()
            .border_color(theme::surface0())
            .bg(theme::mantle())
            .child(div().text_color(theme::text()).child("No connections yet"))
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme::subtext())
                    .child("Add a local folder or a cloud storage account to start browsing."),
            )
            .child(button(
                "home-empty-add",
                "+ Add connection",
                true,
                cx.listener(|this, _, window, cx| this.open_form(BackendKind::ALL[0], window, cx)),
            ))
            .into_any_element();
    }
    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .children(connections.iter().enumerate().map(|(i, conn)| {
            let id = conn.id;
            card(("home-conn", i))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate(id, String::new(), window, cx)
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(super::backend_icon(conn.kind, 32.))
                        .child(pill(conn.kind.label()))
                        .child(div().flex_1())
                        .child(super::icon_tool_button(
                            ("home-conn-edit", i),
                            "square.and.pencil",
                            "✎",
                            true,
                            cx.listener(move |this, _, window, cx| {
                                // Don't also open the connection (the card's click).
                                cx.stop_propagation();
                                this.edit_connection(id, window, cx)
                            }),
                        )),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(15.))
                        .text_color(theme::text())
                        .child(conn.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(12.))
                        .text_color(theme::overlay0())
                        .child(conn.subtitle()),
                )
        }))
        .into_any_element()
}

fn recent_list(
    recent: &[(RecentLocation, String, BackendKind)],
    now: u64,
    cx: &mut Context<Workspace>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .rounded_lg()
        .border_1()
        .border_color(theme::surface0())
        .bg(theme::mantle())
        .overflow_hidden()
        .children(recent.iter().enumerate().map(|(i, (r, name, kind))| {
            let (conn_id, path) = (r.connection, r.path.clone());
            div()
                .id(("home-recent", i))
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .when(i > 0, |d| d.border_t_1().border_color(theme::surface0()))
                .cursor_pointer()
                .hover(|s| s.bg(theme::surface0()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.activate(conn_id, path.clone(), window, cx)
                }))
                .child(div().child("📁"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .text_color(theme::text())
                                .child(format!("/{}", r.path)),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .text_color(theme::overlay0())
                                .child(format!("{name} · {}", kind.label())),
                        ),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::overlay0())
                        .child(time_ago(r.visited_at, now)),
                )
        }))
        .into_any_element()
}

fn backends_grid(cx: &mut Context<Workspace>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .children(BackendKind::ALL.iter().map(|&kind| {
            card(("home-backend", kind as usize))
                .on_click(cx.listener(move |this, _, window, cx| this.open_form(kind, window, cx)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(super::backend_icon(kind, 24.))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(theme::text())
                                .child(kind.label()),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::subtext())
                        .child(kind.description()),
                )
                .child(div().text_size(px(12.)).text_color(theme::blue()).child(
                    if kind == BackendKind::AzureAccount {
                        "Sign in with Microsoft →"
                    } else {
                        "Add connection →"
                    },
                ))
        }))
        .into_any_element()
}

fn shortcuts() -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .gap_y_2()
        .children(SHORTCUTS.iter().map(|(keys, action)| {
            div()
                .w(px(280.))
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .min_w(px(72.))
                        .flex()
                        .justify_center()
                        .px_1p5()
                        .py_0p5()
                        .rounded_sm()
                        .border_1()
                        .border_color(theme::surface1())
                        .bg(theme::crust())
                        .text_size(px(11.))
                        .text_color(theme::text())
                        .child(*keys),
                )
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(theme::subtext())
                        .child(*action),
                )
        }))
        .into_any_element()
}
