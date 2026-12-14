//! File browser for a single connection, laid out like a Finder window:
//! unified toolbar, list with columns, details pane, path bar and status bar.

use std::path::PathBuf;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyBinding,
    MouseButton, PathPromptOptions, PromptLevel, ScrollStrategy, SharedString, Subscription,
    UniformListScrollHandle, Window, actions, div, img, prelude::*, px, uniform_list,
};

use super::text_input::{InputEvent, TextInput};
use super::{
    TOOLBAR_H, drag_region, format_date_time, format_modified, format_size, icon_tool_button,
    kind_label, now_unix, theme, tool_button,
};
use crate::runtime::spawn_io;
use crate::storage::Source;
use crate::storage::azure::session::DataAccessDenied;
use crate::storage::ops::{self, Details, Item};

/// Widths of the metadata columns in the file list.
const SIZE_W: f32 = 76.;
const KIND_W: f32 = 104.;
const MODIFIED_W: f32 = 112.;

actions!(
    browser,
    [
        SelectNext,
        SelectPrev,
        OpenSelected,
        GoUp,
        Refresh,
        DeleteSelected,
        NewFolder,
        Upload,
        Download,
        FocusFilter
    ]
);

pub fn bind_keys(cx: &mut App) {
    let ctx = Some("Browser");
    cx.bind_keys([
        KeyBinding::new("down", SelectNext, ctx),
        KeyBinding::new("up", SelectPrev, ctx),
        KeyBinding::new("enter", OpenSelected, ctx),
        KeyBinding::new("backspace", GoUp, ctx),
        KeyBinding::new("cmd-up", GoUp, ctx),
        KeyBinding::new("cmd-r", Refresh, ctx),
        KeyBinding::new("cmd-backspace", DeleteSelected, ctx),
        KeyBinding::new("cmd-shift-n", NewFolder, ctx),
        KeyBinding::new("cmd-u", Upload, ctx),
        KeyBinding::new("cmd-d", Download, ctx),
        KeyBinding::new("cmd-f", FocusFilter, ctx),
    ]);
}

#[derive(Clone)]
enum Status {
    Info(String),
    Error(String),
}

pub struct Browser {
    source: Source,
    /// Connection name, shown for the root folder and at the start of the path bar.
    title: SharedString,
    /// Connection details (bucket, endpoint…), shown under the toolbar title.
    subtitle: SharedString,
    cwd: String,
    items: Vec<Item>,
    /// Indices into `items` of the rows shown: all of them, or those whose
    /// name matches the filter. The list is drawn from this.
    visible: Vec<usize>,
    /// Filter field in the toolbar, and its text as last applied.
    filter: Entity<TextInput>,
    filter_text: String,
    _filter_subs: [Subscription; 2],
    /// Index into `items` (not into `visible`).
    selected: Option<usize>,
    details: Option<Details>,
    loading: bool,
    list_error: Option<String>,
    /// The listing failed for lack of an Azure data role; offer the account key.
    offer_account_key: bool,
    status: Option<Status>,
    /// Bumped on every navigation; results from older generations are dropped.
    generation: u64,
    busy: bool,
    new_folder: Option<(Entity<TextInput>, Subscription)>,
    scroll: UniformListScrollHandle,
    focus_handle: FocusHandle,
}

pub enum BrowserEvent {
    /// A folder was listed successfully (path relative to the connection root).
    Navigated(String),
}

impl EventEmitter<BrowserEvent> for Browser {}

impl Focusable for Browser {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Browser {
    /// Open `source` at `start` (`""` for the root, otherwise a folder path ending in `/`).
    pub fn new(
        source: Source,
        start: String,
        title: SharedString,
        subtitle: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let filter = cx.new(|cx| TextInput::new("Filter", cx).compact());
        let filter_subs = [
            // Re-filter when the text changes (not on every cursor move).
            cx.observe(&filter, |this, filter, cx| {
                let text = filter.read(cx).text();
                if text != this.filter_text {
                    this.filter_text = text;
                    this.apply_filter(cx);
                }
            }),
            cx.subscribe_in(&filter, window, |this, _, event, window, cx| match event {
                // Enter: go to the list, on the first match if nothing is selected.
                InputEvent::Submit => {
                    if this.selected.is_none()
                        && let Some(&first) = this.visible.first()
                    {
                        this.select(first, cx);
                    }
                    window.focus(&this.focus_handle, cx);
                }
                // Esc: clear the filter and go back to the list.
                InputEvent::Cancel => {
                    this.clear_filter(cx);
                    window.focus(&this.focus_handle, cx);
                }
            }),
        ];
        let mut this = Self {
            source,
            title,
            subtitle,
            cwd: String::new(),
            items: Vec::new(),
            visible: Vec::new(),
            filter,
            filter_text: String::new(),
            _filter_subs: filter_subs,
            selected: None,
            details: None,
            loading: false,
            list_error: None,
            offer_account_key: false,
            status: None,
            generation: 0,
            busy: false,
            new_folder: None,
            scroll: UniformListScrollHandle::new(),
            focus_handle: cx.focus_handle(),
        };
        this.navigate(start, cx);
        this
    }

    fn navigate(&mut self, path: String, cx: &mut Context<Self>) {
        self.generation += 1;
        let generation = self.generation;
        self.cwd = path.clone();
        self.items.clear();
        self.visible.clear();
        // A filter belongs to the folder it was typed in.
        self.clear_filter(cx);
        self.selected = None;
        self.details = None;
        self.list_error = None;
        self.offer_account_key = false;
        self.loading = true;
        cx.notify();

        let source = self.source.clone();
        let task = spawn_io(cx, async move { source.list(&path).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.loading = false;
                match result {
                    Ok(items) => {
                        this.items = items;
                        this.visible = filter_items(&this.items, &this.filter_text);
                        cx.emit(BrowserEvent::Navigated(this.cwd.clone()));
                    }
                    Err(e) => {
                        this.offer_account_key = e.downcast_ref::<DataAccessDenied>().is_some();
                        this.list_error = Some(format!("{e:#}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.navigate(self.cwd.clone(), cx);
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        if !self.cwd.is_empty() {
            self.navigate(ops::parent(&self.cwd), cx);
        }
    }

    fn select(&mut self, ix: usize, cx: &mut Context<Self>) {
        let Some(item) = self.items.get(ix) else {
            return;
        };
        self.selected = Some(ix);
        self.details = None;
        if let Some(row) = self.visible.iter().position(|&i| i == ix) {
            self.scroll.scroll_to_item(row, ScrollStrategy::Center);
        }
        cx.notify();

        let generation = self.generation;
        let path = item.path.clone();
        let source = self.source.clone();
        let task = spawn_io(cx, async move { source.stat(&path).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                // Ignore if the user navigated or picked another item meanwhile.
                if this.generation != generation || this.selected != Some(ix) {
                    return;
                }
                match result {
                    Ok(d) => this.details = Some(d),
                    Err(e) => this.status = Some(Status::Error(format!("{e:#}"))),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open(&mut self, ix: usize, cx: &mut Context<Self>) {
        match self.items.get(ix) {
            Some(item) if item.is_dir => self.navigate(item.path.clone(), cx),
            Some(_) => self.download(cx),
            None => {}
        }
    }

    fn selected_item(&self) -> Option<&Item> {
        self.selected.and_then(|ix| self.items.get(ix))
    }

    fn set_status(&mut self, status: Status, cx: &mut Context<Self>) {
        self.status = Some(status);
        cx.notify();
    }

    fn download(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.selected_item().filter(|i| !i.is_dir).cloned() else {
            return;
        };
        let dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let picked = cx.prompt_for_new_path(&dir, Some(&item.name));
        let source = self.source.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = picked.await else {
                return;
            };
            let (tx, mut rx) = mpsc::unbounded::<u64>();
            let task = cx.update(|cx| {
                let (path, dest) = (item.path.clone(), dest.clone());
                spawn_io(cx, async move {
                    source
                        .download(&path, &dest, |n| {
                            let _ = tx.unbounded_send(n);
                        })
                        .await
                })
            });
            this.update(cx, |this, cx| {
                this.busy = true;
                this.set_status(Status::Info(format!("Downloading {}…", item.name)), cx);
            })
            .ok();
            while let Some(n) = rx.next().await {
                let msg = format!("Downloading {}… {}", item.name, format_size(n));
                this.update(cx, |this, cx| this.set_status(Status::Info(msg), cx))
                    .ok();
            }
            let result = task.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                let status = match result {
                    Ok(n) => Status::Info(format!(
                        "Downloaded {} ({}) to {}",
                        item.name,
                        format_size(n),
                        dest.display()
                    )),
                    Err(e) => Status::Error(format!("Download failed: {e:#}")),
                };
                this.set_status(status, cx);
            })
            .ok();
        })
        .detach();
    }

    fn upload(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Upload".into()),
        });
        let source = self.source.clone();
        let cwd = self.cwd.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.busy = true;
                cx.notify();
            })
            .ok();
            let count = paths.len();
            let mut failures = Vec::new();
            for (i, src) in paths.into_iter().enumerate() {
                let name = src
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let dest = format!("{cwd}{name}");
                let (tx, mut rx) = mpsc::unbounded::<u64>();
                let source = source.clone();
                let task = cx.update(|cx| {
                    spawn_io(cx, async move {
                        source
                            .upload(&src, &dest, |n| {
                                let _ = tx.unbounded_send(n);
                            })
                            .await
                    })
                });
                while let Some(n) = rx.next().await {
                    let msg = format!("Uploading {name} ({}/{count})… {}", i + 1, format_size(n));
                    this.update(cx, |this, cx| this.set_status(Status::Info(msg), cx))
                        .ok();
                }
                if let Err(e) = task.await {
                    failures.push(format!("{name}: {e:#}"));
                }
            }
            this.update(cx, |this, cx| {
                this.busy = false;
                let status = if failures.is_empty() {
                    Status::Info(format!("Uploaded {count} file(s)"))
                } else {
                    Status::Error(format!("Upload failed — {}", failures.join("; ")))
                };
                this.set_status(status, cx);
                if this.cwd == cwd {
                    this.refresh(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.selected_item().cloned() else {
            return;
        };
        let detail = if item.is_dir {
            "This folder and everything inside it will be permanently deleted."
        } else {
            "This file will be permanently deleted."
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            &format!("Delete “{}”?", item.name),
            Some(detail),
            &["Delete", "Cancel"],
            cx,
        );
        let source = self.source.clone();
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let path = item.path.clone();
            let task = cx.update(|cx| spawn_io(cx, async move { source.delete(&path).await }));
            let result = task.await;
            this.update(cx, |this, cx| {
                let status = match result {
                    Ok(()) => Status::Info(format!("Deleted {}", item.name)),
                    Err(e) => Status::Error(format!("Delete failed: {e:#}")),
                };
                this.set_status(status, cx);
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    fn start_new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.new(|cx| TextInput::new("Folder name", cx));
        let sub = cx.subscribe_in(
            &input,
            window,
            |this, input, event, window, cx| match event {
                InputEvent::Submit => {
                    let name = input.read(cx).text().trim().to_string();
                    if !name.is_empty() {
                        this.create_folder(name, cx);
                    }
                    this.new_folder = None;
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
                InputEvent::Cancel => {
                    this.new_folder = None;
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }
            },
        );
        window.focus(&input.focus_handle(cx), cx);
        self.new_folder = Some((input, sub));
        cx.notify();
    }

    fn create_folder(&mut self, name: String, cx: &mut Context<Self>) {
        let source = self.source.clone();
        let cwd = self.cwd.clone();
        let task = spawn_io(cx, async move { source.create_dir(&cwd, &name).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(path) => this.status = Some(Status::Info(format!("Created {path}"))),
                    Err(e) => {
                        this.status = Some(Status::Error(format!("Create folder failed: {e:#}")))
                    }
                }
                this.refresh(cx);
            })
            .ok();
        })
        .detach();
    }

    // ---- filter ----

    /// Recompute the visible rows; drop the selection if it was filtered out.
    fn apply_filter(&mut self, cx: &mut Context<Self>) {
        self.visible = filter_items(&self.items, &self.filter_text);
        if self.selected.is_some_and(|ix| !self.visible.contains(&ix)) {
            self.selected = None;
            self.details = None;
        }
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn clear_filter(&mut self, cx: &mut Context<Self>) {
        if !self.filter_text.is_empty() {
            self.filter_text.clear();
            self.filter.update(cx, |f, cx| f.set_text("", cx));
            self.apply_filter(cx);
        }
    }

    fn focus_filter(&mut self, _: &FocusFilter, window: &mut Window, cx: &mut Context<Self>) {
        let handle = self.filter.focus_handle(cx);
        window.focus(&handle, cx);
    }

    // ---- keyboard actions ----

    /// Position of the selection among the visible rows.
    fn selected_row(&self) -> Option<usize> {
        let ix = self.selected?;
        self.visible.iter().position(|&i| i == ix)
    }

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected_row().map_or(0, |row| row + 1);
        if let Some(&ix) = self.visible.get(next) {
            self.select(ix, cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(row) = self.selected_row().filter(|row| *row > 0) {
            self.select(self.visible[row - 1], cx);
        }
    }

    fn open_selected(&mut self, _: &OpenSelected, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.selected {
            self.open(i, cx);
        }
    }

    fn on_go_up(&mut self, _: &GoUp, _: &mut Window, cx: &mut Context<Self>) {
        self.go_up(cx);
    }

    fn on_refresh(&mut self, _: &Refresh, _: &mut Window, cx: &mut Context<Self>) {
        self.refresh(cx);
    }

    fn on_delete(&mut self, _: &DeleteSelected, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_some() && self.writable() {
            self.delete(window, cx);
        }
    }

    fn on_new_folder(&mut self, _: &NewFolder, window: &mut Window, cx: &mut Context<Self>) {
        if self.writable() {
            self.start_new_folder(window, cx);
        }
    }

    fn on_upload(&mut self, _: &Upload, _: &mut Window, cx: &mut Context<Self>) {
        if !self.busy && self.writable() {
            self.upload(cx);
        }
    }

    fn on_download(&mut self, _: &Download, _: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.download(cx);
        }
    }

    /// Whether files can be added or removed in the current folder (not at
    /// the Azure levels above containers).
    fn writable(&self) -> bool {
        self.source.writable(&self.cwd)
    }

    /// Switch the current Azure storage account to its access key, then retry.
    fn use_account_key(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.source.azure().cloned() else {
            return;
        };
        let cwd = self.cwd.clone();
        self.loading = true;
        self.list_error = None;
        self.offer_account_key = false;
        cx.notify();
        let task = spawn_io(cx, async move { session.use_account_key(&cwd).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.status = Some(Status::Info(
                        "Using the account key for this storage account".into(),
                    ));
                    this.refresh(cx);
                }
                Err(e) => {
                    this.loading = false;
                    this.list_error = Some(format!("Couldn't get the account key: {e:#}"));
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---- rendering ----

    /// Folders from the root to `cwd`: (label, path). The root is the connection.
    fn crumbs(&self) -> Vec<(SharedString, String)> {
        let mut crumbs = vec![(self.title.clone(), String::new())];
        let mut acc = String::new();
        for seg in self.cwd.split('/').filter(|s| !s.is_empty()) {
            acc.push_str(seg);
            acc.push('/');
            let label = self.source.label(&acc).unwrap_or_else(|| seg.to_string());
            crumbs.push((label.into(), acc.clone()));
        }
        crumbs
    }

    /// Finder-style path bar along the bottom: icon + name for each folder.
    fn render_path_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let crumbs = self.crumbs();
        let last = crumbs.len() - 1;
        let folder = crate::system::file_icon("", true);
        div()
            .h(px(24.))
            .flex_none()
            .flex()
            .items_center()
            .gap_0p5()
            .px_2()
            .overflow_hidden()
            .border_t_1()
            .border_color(theme::separator())
            .bg(theme::crust())
            .text_size(px(12.))
            .children(crumbs.into_iter().enumerate().map(|(i, (label, path))| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_0p5()
                    .when(i > 0, |d| {
                        d.child(div().text_color(theme::overlay0()).child("›"))
                    })
                    .child(
                        div()
                            .id(("crumb", i))
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_1()
                            .rounded_sm()
                            .text_color(if i == last {
                                theme::text()
                            } else {
                                theme::subtext()
                            })
                            .hover(|s| s.bg(theme::surface0()))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.navigate(path.clone(), cx)),
                            )
                            .children(folder.clone().map(|icon| img(icon).size(px(14.))))
                            .child(label),
                    )
            }))
    }

    /// The unified toolbar: back button, folder title, then actions. Empty
    /// parts of it drag the window, like a native title bar.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let has_sel = self.selected.is_some();
        let file_sel = self.selected_item().is_some_and(|i| !i.is_dir);
        let idle = !self.busy;
        let writable = self.writable();
        let folder_name = self
            .crumbs()
            .pop()
            .map(|(label, _)| label)
            .unwrap_or_else(|| self.title.clone());
        let subtitle = if self.cwd.is_empty() {
            self.subtitle.clone()
        } else {
            self.title.clone()
        };
        drag_region(div())
            .h(px(TOOLBAR_H))
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .border_b_1()
            .border_color(theme::separator())
            .child(
                tool_button(
                    "up",
                    "‹",
                    !self.cwd.is_empty(),
                    cx.listener(|this, _, _, cx| this.go_up(cx)),
                )
                .text_size(px(20.))
                .w(px(28.))
                .justify_center(),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .pl_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .truncate()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::text())
                            .child(folder_name),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .text_color(theme::overlay0())
                            .child(subtitle),
                    ),
            )
            .child(tool_button(
                "mkdir",
                "New Folder",
                writable,
                cx.listener(|this, _, window, cx| this.start_new_folder(window, cx)),
            ))
            .child(tool_button(
                "upload",
                "Upload",
                idle && writable,
                cx.listener(|this, _, _, cx| this.upload(cx)),
            ))
            .child(tool_button(
                "download",
                "Download",
                idle && file_sel,
                cx.listener(|this, _, _, cx| this.download(cx)),
            ))
            .child(tool_button(
                "delete",
                "Delete",
                has_sel && writable,
                cx.listener(|this, _, window, cx| this.delete(window, cx)),
            ))
            .child(icon_tool_button(
                "refresh",
                "arrow.clockwise",
                "⟳",
                true,
                cx.listener(|this, _, _, cx| this.refresh(cx)),
            ))
            .child(
                div()
                    .w(px(180.))
                    .flex_none()
                    .ml_1()
                    // Clicking or selecting text in the field must not drag the window.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.filter.clone()),
            )
    }

    fn render_list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.loading {
            div()
                .p_4()
                .text_color(theme::subtext())
                .child("Loading…")
                .into_any_element()
        } else if let Some(err) = &self.list_error {
            div()
                .p_4()
                .flex()
                .flex_col()
                .items_start()
                .gap_3()
                .child(div().text_color(theme::red()).child(err.clone()))
                .when(self.offer_account_key, |d| {
                    d.child(super::button(
                        "use-key",
                        "Use account key instead",
                        true,
                        cx.listener(|this, _, _, cx| this.use_account_key(cx)),
                    ))
                })
                .into_any_element()
        } else if self.items.is_empty() {
            div()
                .p_4()
                .text_color(theme::overlay0())
                .child("This folder is empty")
                .into_any_element()
        } else if self.visible.is_empty() {
            div()
                .p_4()
                .text_color(theme::overlay0())
                .child(format!("No items match “{}”", self.filter_text.trim()))
                .into_any_element()
        } else {
            uniform_list(
                "entries",
                self.visible.len(),
                cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                    let now = now_unix();
                    // Like AppKit: the selection is accent-colored while the list
                    // has focus in the key window, and grey otherwise.
                    let emphasized =
                        window.is_window_active() && this.focus_handle.is_focused(window);
                    range
                        .map(|row_ix| {
                            let ix = this.visible[row_ix];
                            let item = &this.items[ix];
                            let selected = this.selected == Some(ix);
                            let row = Row::new(selected, emphasized);
                            let icon = crate::system::file_icon(&item.name, item.is_dir);
                            div()
                                .id(ix)
                                .w_full()
                                .flex()
                                .items_center()
                                .gap_2()
                                .h(px(24.))
                                .text_size(px(13.))
                                .px_2()
                                .rounded(px(5.))
                                .text_color(row.text)
                                .when_some(row.bg, |d, bg| d.bg(bg))
                                .when(row.bg.is_none() && row_ix % 2 == 1, |d| {
                                    d.bg(theme::row_stripe())
                                })
                                .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                                    window.focus(&this.focus_handle, cx);
                                    if ev.click_count() >= 2 {
                                        this.open(ix, cx);
                                    } else {
                                        this.select(ix, cx);
                                    }
                                }))
                                .child(match icon {
                                    Some(icon) => {
                                        img(icon).size(px(16.)).flex_none().into_any_element()
                                    }
                                    None => div()
                                        .w(px(16.))
                                        .flex_none()
                                        .text_size(px(12.))
                                        .child(if item.is_dir { "📁" } else { "📄" })
                                        .into_any_element(),
                                })
                                .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
                                .child(
                                    meta_cell(SIZE_W, row.meta)
                                        .text_right()
                                        .child(item.size.map(format_size).unwrap_or_default()),
                                )
                                .child(
                                    meta_cell(KIND_W, row.meta).child(
                                        item.kind
                                            .map(str::to_string)
                                            .unwrap_or_else(|| kind_label(&item.name, item.is_dir)),
                                    ),
                                )
                                .child(
                                    meta_cell(MODIFIED_W, row.meta).child(
                                        item.modified
                                            .map(|t| format_modified(t, now))
                                            .unwrap_or_default(),
                                    ),
                                )
                        })
                        .collect()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .px_2()
            .pt_1()
            .into_any_element()
        };
        let header =
            (!self.loading && self.list_error.is_none() && !self.visible.is_empty()).then(|| {
                let col = |w: f32, label: &'static str| {
                    div().w(px(w)).flex_none().truncate().child(label)
                };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .h(px(24.))
                    .mx_2()
                    .px_2()
                    .border_b_1()
                    .border_color(theme::separator())
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::subtext())
                    .child(div().w(px(16.)).flex_none())
                    .child(div().flex_1().child("Name"))
                    .child(col(SIZE_W, "Size").text_right())
                    .child(col(KIND_W, "Kind"))
                    .child(col(MODIFIED_W, "Modified"))
            });
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .children(header)
            .child(body)
    }

    fn render_details(&self) -> impl IntoElement {
        let row = |label: &'static str, value: String| {
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(theme::overlay0())
                        .child(label),
                )
                .child(div().text_color(theme::text()).child(value))
        };
        let content = match (self.selected_item(), &self.details) {
            (None, _) => div()
                .text_color(theme::overlay0())
                .child("Select an item to see details"),
            (Some(item), None) => div()
                .text_color(theme::subtext())
                .child(format!("{}…", item.name)),
            (Some(item), Some(d)) => div()
                .flex()
                .flex_col()
                .gap_3()
                .child(row("Name", item.name.clone()))
                // Azure subscriptions etc. have ids for paths; not worth showing.
                .when(item.kind.is_none(), |el| {
                    el.child(row("Path", format!("/{}", d.path)))
                })
                .child(row(
                    "Type",
                    match item.kind {
                        Some(kind) => kind.into(),
                        None if d.is_dir => "Folder".into(),
                        None => "File".into(),
                    },
                ))
                .when(!d.is_dir, |el| el.child(row("Size", format_size(d.size))))
                .when_some(d.last_modified, |el, secs| {
                    el.child(row("Modified", format_date_time(secs)))
                })
                .when_some(d.content_type.clone(), |el, v| {
                    el.child(row("Content type", v))
                })
                .when_some(d.etag.clone(), |el, v| el.child(row("ETag", v))),
        };
        div()
            .w(px(250.))
            .h_full()
            .p_4()
            .border_l_1()
            .border_color(theme::separator())
            .bg(theme::mantle())
            .text_size(px(13.))
            .child(content)
    }

    fn render_status(&self) -> impl IntoElement {
        let (text, color): (SharedString, _) = match &self.status {
            Some(Status::Info(s)) => (s.clone().into(), theme::subtext()),
            Some(Status::Error(s)) => (s.clone().into(), theme::red()),
            None if !self.filter_text.trim().is_empty() => (
                format!(
                    "Showing {} of {}",
                    self.visible.len(),
                    count_items(self.items.len())
                )
                .into(),
                theme::overlay0(),
            ),
            None => (folder_summary(&self.items).into(), theme::overlay0()),
        };
        // Centered, like the status bar under a Finder window.
        div()
            .h(px(22.))
            .flex_none()
            .px_3()
            .flex()
            .items_center()
            .justify_center()
            .border_t_1()
            .border_color(theme::separator())
            .bg(theme::crust())
            .text_size(px(11.))
            .text_color(color)
            .child(div().truncate().child(text))
    }
}

impl Render for Browser {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .key_context("Browser")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::select_next))
            .on_action(cx.listener(Self::select_prev))
            .on_action(cx.listener(Self::open_selected))
            .on_action(cx.listener(Self::on_go_up))
            .on_action(cx.listener(Self::on_refresh))
            .on_action(cx.listener(Self::on_delete))
            .on_action(cx.listener(Self::on_new_folder))
            .on_action(cx.listener(Self::on_upload))
            .on_action(cx.listener(Self::on_download))
            .on_action(cx.listener(Self::focus_filter))
            .flex()
            .flex_col()
            .size_full()
            .child(self.render_toolbar(cx))
            .when_some(self.new_folder.as_ref(), |el, (input, _)| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .border_b_1()
                        .border_color(theme::separator())
                        .child(
                            div()
                                .text_size(px(13.))
                                .text_color(theme::subtext())
                                .child("New folder:"),
                        )
                        .child(div().flex_1().child(input.clone()))
                        .child(
                            div()
                                .text_size(px(11.))
                                .text_color(theme::overlay0())
                                .child("Enter to create · Esc to cancel"),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_list(cx))
                    .child(self.render_details()),
            )
            .child(self.render_path_bar(cx))
            .child(self.render_status())
    }
}

/// Colors for one file row, depending on selection and focus.
struct Row {
    bg: Option<gpui::Rgba>,
    text: gpui::Rgba,
    meta: gpui::Rgba,
}

impl Row {
    fn new(selected: bool, emphasized: bool) -> Self {
        match (selected, emphasized) {
            (true, true) => Self {
                bg: Some(theme::blue()),
                text: theme::on_accent(),
                meta: theme::on_accent(),
            },
            (true, false) => Self {
                bg: Some(theme::surface1()),
                text: theme::text(),
                meta: theme::text(),
            },
            (false, _) => Self {
                bg: None,
                text: theme::text(),
                meta: theme::subtext(),
            },
        }
    }
}

/// A fixed-width metadata cell (size, kind, modified) in a file row.
fn meta_cell(width: f32, color: gpui::Rgba) -> gpui::Div {
    div()
        .w(px(width))
        .flex_none()
        .truncate()
        .text_size(px(12.))
        .text_color(color)
}

/// Indices of the items whose name contains `query` (case-insensitive,
/// surrounding spaces ignored). An empty query matches everything.
fn filter_items(items: &[Item], query: &str) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    items
        .iter()
        .enumerate()
        .filter(|(_, item)| query.is_empty() || item.name.to_lowercase().contains(&query))
        .map(|(ix, _)| ix)
        .collect()
}

/// "1 item" / "6 items".
fn count_items(n: usize) -> String {
    format!("{n} {}", if n == 1 { "item" } else { "items" })
}

/// Status line for a folder: "6 items · 7.6 MB in 5 files".
/// The total covers files directly in the folder; subfolders would need a
/// recursive listing, which can be slow and costly on big buckets.
fn folder_summary(items: &[Item]) -> String {
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let items_text = count(items.len(), "item", "items");
    let files: Vec<u64> = items
        .iter()
        .filter(|i| !i.is_dir)
        .filter_map(|i| i.size)
        .collect();
    if files.is_empty() {
        return items_text;
    }
    let total = format_size(files.iter().sum());
    format!(
        "{items_text} · {total} in {}",
        count(files.len(), "file", "files")
    )
}

#[cfg(test)]
mod tests {
    use super::{filter_items, folder_summary};
    use crate::storage::ops::Item;

    fn item(name: &str, size: Option<u64>) -> Item {
        Item {
            path: name.into(),
            name: name.trim_end_matches('/').into(),
            is_dir: name.ends_with('/'),
            size,
            modified: None,
            kind: None,
        }
    }

    #[test]
    fn filter() {
        let items = [
            item("Reports", None),
            item("q4-report.pdf", Some(1)),
            item("photo.webp", Some(2)),
        ];
        // empty or blank query: everything, in order
        assert_eq!(filter_items(&items, ""), [0, 1, 2]);
        assert_eq!(filter_items(&items, "  "), [0, 1, 2]);
        // case-insensitive substring, surrounding spaces ignored
        assert_eq!(filter_items(&items, "REPORT"), [0, 1]);
        assert_eq!(filter_items(&items, " .webp "), [2]);
        assert!(filter_items(&items, "zip").is_empty());
    }

    #[test]
    fn summary() {
        assert_eq!(folder_summary(&[]), "0 items");
        assert_eq!(folder_summary(&[item("docs/", None)]), "1 item");
        assert_eq!(
            folder_summary(&[
                item("docs/", None),
                item("a.txt", Some(1024)),
                item("b.txt", Some(512))
            ]),
            "3 items · 1.5 KB in 2 files"
        );
        assert_eq!(
            folder_summary(&[item("a.txt", Some(5))]),
            "1 item · 5 B in 1 file"
        );
    }
}
