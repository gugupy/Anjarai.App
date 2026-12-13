//! Searchable dropdown for choosing a storage backend.
//!
//! Closed, it is a button showing the current backend. Open, a popover
//! covers the button with a search field and the filtered backend list.
//! Keys: ↑/↓ move, Enter picks, Esc closes. Clicking outside closes it.

use gpui::{
    App, Context, Div, Entity, EventEmitter, Focusable, KeyBinding, Stateful, Subscription, Window,
    actions, anchored, deferred, div, prelude::*, px,
};

use super::text_input::{InputEvent, TextInput};
use super::theme;
use crate::storage::BackendKind;

actions!(backend_picker, [HighlightNext, HighlightPrev]);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("BackendPicker");
    cx.bind_keys([
        KeyBinding::new("down", HighlightNext, ctx),
        KeyBinding::new("up", HighlightPrev, ctx),
    ]);
}

pub enum PickerEvent {
    Picked(BackendKind),
    Dismissed,
}

impl EventEmitter<PickerEvent> for BackendPicker {}

pub struct BackendPicker {
    selected: BackendKind,
    open: bool,
    search: Entity<TextInput>,
    /// Index into the *filtered* list.
    highlighted: usize,
    _subs: Vec<Subscription>,
}

impl BackendPicker {
    pub fn new(selected: BackendKind, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search backends…", cx));
        let subs = vec![
            // Re-filter as the user types.
            cx.observe(&search, |this, _, cx| {
                this.highlighted = 0;
                cx.notify();
            }),
            cx.subscribe(&search, |this, _, event: &InputEvent, cx| match event {
                InputEvent::Submit => {
                    if let Some(kind) = this.matches(cx).get(this.highlighted).copied() {
                        this.pick(kind, cx);
                    }
                }
                InputEvent::Cancel => this.close(cx),
            }),
        ];
        Self {
            selected,
            open: false,
            search,
            highlighted: 0,
            _subs: subs,
        }
    }

    fn matches(&self, cx: &App) -> Vec<BackendKind> {
        let query = self.search.read(cx).text();
        BackendKind::ALL
            .iter()
            .copied()
            .filter(|k| k.matches(&query))
            .collect()
    }

    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = true;
        self.search.update(cx, |s, cx| s.set_text("", cx));
        self.highlighted = BackendKind::ALL
            .iter()
            .position(|k| *k == self.selected)
            .unwrap_or(0);
        let handle = self.search.focus_handle(cx);
        window.focus(&handle, cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.emit(PickerEvent::Dismissed);
            cx.notify();
        }
    }

    fn pick(&mut self, kind: BackendKind, cx: &mut Context<Self>) {
        self.selected = kind;
        self.open = false;
        cx.emit(PickerEvent::Picked(kind));
        cx.notify();
    }

    fn highlight_next(&mut self, _: &HighlightNext, _: &mut Window, cx: &mut Context<Self>) {
        let n = self.matches(cx).len();
        if n > 0 {
            self.highlighted = (self.highlighted + 1) % n;
            cx.notify();
        }
    }

    fn highlight_prev(&mut self, _: &HighlightPrev, _: &mut Window, cx: &mut Context<Self>) {
        let n = self.matches(cx).len();
        if n > 0 {
            self.highlighted = (self.highlighted + n - 1) % n;
            cx.notify();
        }
    }

    fn render_option(&self, ix: usize, kind: BackendKind, cx: &mut Context<Self>) -> Stateful<Div> {
        let highlighted = ix == self.highlighted;
        let selected = kind == self.selected;
        div()
            .id(("backend-option", ix))
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .cursor_pointer()
            .when(highlighted, |d| d.bg(theme::surface0()))
            .hover(|s| s.bg(theme::surface0()))
            .on_click(cx.listener(move |this, _, _, cx| this.pick(kind, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::text())
                            .child(kind.label()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(theme::overlay0())
                            .child(kind.description()),
                    ),
            )
            .child(
                div()
                    .w(px(14.))
                    .text_color(theme::blue())
                    .when(selected, |d| d.child("✓")),
            )
    }

    fn render_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let matches = self.matches(cx);
        div()
            .id("backend-popover")
            .key_context("BackendPicker")
            .on_action(cx.listener(Self::highlight_next))
            .on_action(cx.listener(Self::highlight_prev))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close(cx)))
            .occlude()
            .w(px(420.))
            .p_1p5()
            .flex()
            .flex_col()
            .gap_1()
            .rounded_lg()
            .border_1()
            .border_color(theme::surface1())
            .bg(theme::base())
            .shadow_lg()
            .child(self.search.clone())
            .child(
                div()
                    .id("backend-options")
                    .max_h(px(OPTIONS_MAX_H))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .when(matches.is_empty(), |d| {
                        d.child(
                            div()
                                .px_2()
                                .py_2()
                                .text_size(px(12.))
                                .text_color(theme::overlay0())
                                .child("No backends match"),
                        )
                    })
                    .children(
                        matches
                            .iter()
                            .enumerate()
                            .map(|(ix, kind)| self.render_option(ix, *kind, cx)),
                    ),
            )
    }
}

/// Tallest the option list gets before it scrolls. With the search field and
/// padding, the open dropdown is at most `POPOVER_MAX_H` tall.
const OPTIONS_MAX_H: f32 = 220.;
pub const POPOVER_MAX_H: f32 = OPTIONS_MAX_H + 50.;

impl Render for BackendPicker {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trigger = div()
            .id("backend-trigger")
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_md()
            .border_1()
            .border_color(theme::surface1())
            .bg(theme::crust())
            .cursor_pointer()
            .hover(|s| s.border_color(theme::blue()))
            .on_click(cx.listener(|this, _, window, cx| this.open(window, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(theme::text())
                            .child(self.selected.label()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(theme::overlay0())
                            .child(self.selected.description()),
                    ),
            )
            .child(div().text_color(theme::subtext()).child("▾"));

        div()
            .relative()
            .w_full()
            .child(trigger)
            .when(self.open, |d| {
                // Anchor the popover at the trigger's top-left so it covers it; it is
                // deferred so it paints above the rest of the form.
                d.child(
                    div().absolute().top_0().left_0().child(deferred(
                        anchored()
                            .snap_to_window_with_margin(px(8.))
                            .child(self.render_popover(cx)),
                    )),
                )
            })
    }
}
