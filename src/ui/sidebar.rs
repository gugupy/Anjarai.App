//! The source-list sidebar, as in Finder: translucent over the window blur,
//! with the traffic lights in its top strip. Shows Home and the saved
//! connections; clicks call back into the [`Workspace`].

use gpui::{Context, Div, FontWeight, Stateful, div, img, prelude::*, px};
use uuid::Uuid;

use super::workspace::Workspace;
use super::{TOOLBAR_H, backend_icon, drag_region, icon_button, icon_tool_button, theme};
use crate::brand;
use crate::storage::{BackendKind, Connection};

pub const WIDTH: f32 = 220.;

/// `active` is the connection being browsed; `None` with `on_home` means Home.
pub fn render(
    connections: &[Connection],
    active: Option<Uuid>,
    on_home: bool,
    cx: &mut Context<Workspace>,
) -> Div {
    div()
        .w(px(WIDTH))
        .h_full()
        .flex()
        .flex_col()
        .bg(theme::sidebar())
        .border_r_1()
        .border_color(theme::separator())
        .child(drag_region(div().h(px(TOOLBAR_H)).flex_none()))
        .child(
            div().px_2().child(
                row("nav-home", on_home)
                    .on_click(cx.listener(|this, _, window, cx| this.go_home(window, cx)))
                    .child(img(brand::logo()).size(px(16.)).flex_none())
                    .child(div().flex_1().child("Home")),
            ),
        )
        .child(section_header(cx))
        .child(
            div()
                .id("connections")
                .flex_1()
                .overflow_y_scroll()
                .px_2()
                .children(
                    connections
                        .iter()
                        .enumerate()
                        .map(|(i, conn)| connection_row(i, conn, active == Some(conn.id), cx)),
                ),
        )
}

/// "Connections" label with the + button that opens the new-connection form.
fn section_header(cx: &mut Context<Workspace>) -> Div {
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
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::overlay0())
                .child("Connections"),
        )
        .child(
            icon_tool_button(
                "add",
                "plus",
                "+",
                true,
                cx.listener(|this, _, window, cx| this.open_form(BackendKind::ALL[0], window, cx)),
            )
            .h(px(20.))
            .px_1p5(),
        )
}

/// One saved connection: icon, name (wrapping onto more lines if long), and
/// edit / remove buttons at the right that appear on hover.
fn connection_row(
    i: usize,
    conn: &Connection,
    selected: bool,
    cx: &mut Context<Workspace>,
) -> Stateful<Div> {
    let id = conn.id;
    row(("conn", i), selected)
        .group("conn")
        .on_click(
            cx.listener(move |this, _, window, cx| this.activate(id, String::new(), window, cx)),
        )
        .child(backend_icon(conn.kind, 16.))
        .child(div().flex_1().min_w_0().child(conn.name.clone()))
        .child(
            // Hidden but still taking space, so the name doesn't rewrap on hover.
            div()
                .flex()
                .flex_none()
                .gap_0p5()
                .invisible()
                .group_hover("conn", |s| s.visible())
                .child(row_action(
                    ("edit", i),
                    "pencil",
                    "✎",
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.edit_connection(id, window, cx)
                    }),
                ))
                .child(row_action(
                    ("remove", i),
                    "xmark",
                    "×",
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.remove(id, window, cx)
                    }),
                )),
        )
}

/// A small icon button in a connection row. Callers stop propagation so the
/// click doesn't also open the row.
fn row_action(
    id: (&'static str, usize),
    symbol: &'static str,
    fallback: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> Stateful<Div> {
    icon_button(id, symbol, fallback, true, 16., on_click)
}

/// A sidebar row (Home, a connection): 28px, rounded, grey fill when selected.
fn row(id: impl Into<gpui::ElementId>, selected: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_2()
        // At least 28px; a long connection name wraps and grows the row.
        .min_h(px(28.))
        .py_1()
        .px_2()
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(theme::text())
        .when(selected, |d| d.bg(theme::surface1()))
        .when(!selected, |d| d.hover(|s| s.bg(theme::surface0())))
}
