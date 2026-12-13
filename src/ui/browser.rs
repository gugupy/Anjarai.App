//! File browser for a single connection, laid out like a Finder window:
//! unified toolbar, list with columns, details pane, path bar and status bar.

use std::path::PathBuf;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui::{
    App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyBinding,
    PathPromptOptions, PromptLevel, ScrollStrategy, SharedString, Subscription,
    UniformListScrollHandle, Window, actions, div, img, prelude::*, px, uniform_list,
};
use opendal::Operator;

use super::text_input::{InputEvent, TextInput};
use super::{
    TOOLBAR_H, drag_region, format_date_time, format_modified, format_size, kind_label, now_unix,
    theme, tool_button,
};
use crate::runtime::spawn_io;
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
        Download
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
    ]);
}

#[derive(Clone)]
enum Status {
    Info(String),
    Error(String),
}

pub struct Browser {
    op: Operator,
    /// Connection name, shown for the root folder and at the start of the path bar.
    title: SharedString,
    /// Connection details (bucket, endpoint…), shown under the toolbar title.
    subtitle: SharedString,
    cwd: String,
    items: Vec<Item>,
    selected: Option<usize>,
    details: Option<Details>,
    loading: bool,
    list_error: Option<String>,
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
    /// Open `op` at `start` (`""` for the root, otherwise a folder path ending in `/`).
    pub fn new(
        op: Operator,
        start: String,
        title: SharedString,
        subtitle: SharedString,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            op,
            title,
            subtitle,
            cwd: String::new(),
            items: Vec::new(),
            selected: None,
            details: None,
            loading: false,
            list_error: None,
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
        self.selected = None;
        self.details = None;
        self.list_error = None;
        self.loading = true;
        cx.notify();

        let op = self.op.clone();
        let task = spawn_io(cx, async move { ops::list(&op, &path).await });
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
                        cx.emit(BrowserEvent::Navigated(this.cwd.clone()));
                    }
                    Err(e) => this.list_error = Some(format!("{e:#}")),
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
        self.scroll.scroll_to_item(ix, ScrollStrategy::Center);
        cx.notify();

        let generation = self.generation;
        let path = item.path.clone();
        let op = self.op.clone();
        let task = spawn_io(cx, async move { ops::stat(&op, &path).await });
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
        let op = self.op.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = picked.await else {
                return;
            };
            let (tx, mut rx) = mpsc::unbounded::<u64>();
            let task = cx.update(|cx| {
                let (path, dest) = (item.path.clone(), dest.clone());
                spawn_io(cx, async move {
                    ops::download(&op, &path, &dest, |n| {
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
        let op = self.op.clone();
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
                let op = op.clone();
                let task = cx.update(|cx| {
                    spawn_io(cx, async move {
                        ops::upload(&op, &src, &dest, |n| {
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
        let op = self.op.clone();
        cx.spawn(async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let path = item.path.clone();
            let task = cx.update(|cx| spawn_io(cx, async move { ops::delete(&op, &path).await }));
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
        let op = self.op.clone();
        let cwd = self.cwd.clone();
        let task = spawn_io(cx, async move { ops::create_dir(&op, &cwd, &name).await });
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

    // ---- keyboard actions ----

    fn select_next(&mut self, _: &SelectNext, _: &mut Window, cx: &mut Context<Self>) {
        let next = self.selected.map_or(0, |i| i + 1);
        if next < self.items.len() {
            self.select(next, cx);
        }
    }

    fn select_prev(&mut self, _: &SelectPrev, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.selected.filter(|i| *i > 0) {
            self.select(i - 1, cx);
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
        if self.selected.is_some() {
            self.delete(window, cx);
        }
    }

    fn on_new_folder(&mut self, _: &NewFolder, window: &mut Window, cx: &mut Context<Self>) {
        self.start_new_folder(window, cx);
    }

    fn on_upload(&mut self, _: &Upload, _: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.upload(cx);
        }
    }

    fn on_download(&mut self, _: &Download, _: &mut Window, cx: &mut Context<Self>) {
        if !self.busy {
            self.download(cx);
        }
    }

    // ---- rendering ----

    /// Folders from the root to `cwd`: (label, path). The root is the connection.
    fn crumbs(&self) -> Vec<(SharedString, String)> {
        let mut crumbs = vec![(self.title.clone(), String::new())];
        let mut acc = String::new();
        for seg in self.cwd.split('/').filter(|s| !s.is_empty()) {
            acc.push_str(seg);
            acc.push('/');
            crumbs.push((seg.to_string().into(), acc.clone()));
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
                true,
                cx.listener(|this, _, window, cx| this.start_new_folder(window, cx)),
            ))
            .child(tool_button(
                "upload",
                "Upload",
                idle,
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
                has_sel,
                cx.listener(|this, _, window, cx| this.delete(window, cx)),
            ))
            .child(
                tool_button(
                    "refresh",
                    "⟳",
                    true,
                    cx.listener(|this, _, _, cx| this.refresh(cx)),
                )
                .text_size(px(15.))
                .w(px(28.))
                .justify_center(),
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
                .text_color(theme::red())
                .child(err.clone())
                .into_any_element()
        } else if self.items.is_empty() {
            div()
                .p_4()
                .text_color(theme::overlay0())
                .child("This folder is empty")
                .into_any_element()
        } else {
            uniform_list(
                "entries",
                self.items.len(),
                cx.processor(|this, range: std::ops::Range<usize>, window, cx| {
                    let now = now_unix();
                    // Like AppKit: the selection is accent-colored while the list
                    // has focus in the key window, and grey otherwise.
                    let emphasized =
                        window.is_window_active() && this.focus_handle.is_focused(window);
                    range
                        .map(|ix| {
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
                                .when(row.bg.is_none() && ix % 2 == 1, |d| {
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
                                    meta_cell(KIND_W, row.meta)
                                        .child(kind_label(&item.name, item.is_dir)),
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
            (!self.loading && self.list_error.is_none() && !self.items.is_empty()).then(|| {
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
                .child(row("Path", format!("/{}", d.path)))
                .child(row(
                    "Type",
                    if d.is_dir {
                        "Folder".into()
                    } else {
                        "File".into()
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
    use super::folder_summary;
    use crate::storage::ops::Item;

    fn item(name: &str, size: Option<u64>) -> Item {
        Item {
            path: name.into(),
            name: name.trim_end_matches('/').into(),
            is_dir: name.ends_with('/'),
            size,
            modified: None,
        }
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
