//! Modal form for creating or editing a connection, generated from the
//! backend's field schema.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, PathPromptOptions, SharedString,
    Subscription, Task, Window, div, prelude::*, px,
};

use super::backend_picker::{BackendPicker, POPOVER_MAX_H, PickerEvent};
use super::text_input::{InputEvent, TextInput};
use super::{button, primary_button, theme};
use uuid::Uuid;

use crate::runtime::spawn_io;
use crate::storage::azure::auth::{self, SignedIn};
use crate::storage::{BackendKind, Browse, Connection, Field};

pub enum FormEvent {
    Saved {
        connection: Connection,
        /// Secret field values to be stored in the keychain, never in the config file.
        secrets: Vec<(&'static str, String)>,
    },
    Cancelled,
}

impl EventEmitter<FormEvent> for ConnectionForm {}

pub struct ConnectionForm {
    kind: BackendKind,
    picker: Entity<BackendPicker>,
    name: Entity<TextInput>,
    fields: Vec<(Field, Entity<TextInput>)>,
    /// Set when editing a saved connection: its id and original backend.
    editing: Option<(Uuid, BackendKind)>,
    error: Option<SharedString>,
    /// "Sign in with Microsoft" in progress: waiting for the browser.
    signing_in: Option<Task<()>>,
    _picker_sub: Subscription,
    _subs: Vec<Subscription>,
}

impl Focusable for ConnectionForm {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
}

impl ConnectionForm {
    pub fn new(kind: BackendKind, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| TextInput::new("My files", cx));
        let picker = cx.new(|cx| BackendPicker::new(kind, cx));
        let picker_sub = cx.subscribe_in(&picker, window, |this, _, event, window, cx| {
            if let PickerEvent::Picked(kind) = event
                && *kind != this.kind
            {
                this.set_kind(*kind, cx);
            }
            // Hand focus back to the form: first backend field after a pick, else Name.
            let target = match event {
                PickerEvent::Picked(_) => this.fields.first().map(|(_, i)| i).unwrap_or(&this.name),
                PickerEvent::Dismissed => &this.name,
            };
            let handle = target.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        });
        let mut this = Self {
            kind,
            picker,
            _picker_sub: picker_sub,
            name,
            fields: Vec::new(),
            editing: None,
            error: None,
            signing_in: None,
            _subs: Vec::new(),
        };
        this.set_kind(this.kind, cx);
        this
    }

    /// A form for changing a saved connection, filled in with its name and
    /// options. Secrets stay in the keychain and aren't shown: their fields
    /// start empty, and empty means "keep the saved value".
    pub fn edit(connection: &Connection, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(connection.kind, window, cx);
        this.editing = Some((connection.id, connection.kind));
        this.set_kind(connection.kind, cx); // again, now with "keep" placeholders
        this.name
            .update(cx, |i, cx| i.set_text(connection.name.clone(), cx));
        for (field, input) in &this.fields {
            if let Some(value) = connection.options.get(field.key) {
                input.update(cx, |i, cx| i.set_text(value.clone(), cx));
            }
        }
        this
    }

    /// Saved secrets are kept when their field is left empty: only while
    /// editing, and only if the backend hasn't been switched.
    fn keeps_secrets(&self) -> bool {
        self.editing.is_some_and(|(_, kind)| kind == self.kind)
    }

    fn set_kind(&mut self, kind: BackendKind, cx: &mut Context<Self>) {
        self.kind = kind;
        self.error = None;
        self.signing_in = None;
        let name_hint = if kind == BackendKind::AzureAccount {
            "Default: Azure · your account"
        } else {
            "My files"
        };
        self.name
            .update(cx, |i, cx| i.set_placeholder(name_hint, cx));
        let keep = self.keeps_secrets();
        self.fields = kind
            .fields()
            .iter()
            .filter(|f| !f.hidden)
            .map(|f| {
                let input = cx.new(|cx| {
                    let placeholder = if f.secret && keep {
                        "Saved in Keychain · type to replace"
                    } else {
                        f.placeholder
                    };
                    let input = TextInput::new(placeholder, cx);
                    if f.secret { input.masked() } else { input }
                });
                (*f, input)
            })
            .collect();
        self._subs = std::iter::once(&self.name)
            .chain(self.fields.iter().map(|(_, input)| input))
            .map(|input| {
                cx.subscribe(
                    input,
                    |this: &mut Self, _, event: &InputEvent, cx| match event {
                        InputEvent::Submit => this.save(cx),
                        InputEvent::Cancel => cx.emit(FormEvent::Cancelled),
                    },
                )
            })
            .collect();
        cx.notify();
    }

    /// The backend is set up by signing in, not by typing fields.
    fn is_sign_in(&self) -> bool {
        self.kind == BackendKind::AzureAccount
    }

    /// Open Microsoft's sign-in page in the browser and wait for it to come back.
    fn sign_in(&mut self, cx: &mut Context<Self>) {
        if self.signing_in.is_some() {
            return;
        }
        let directory = self
            .fields
            .iter()
            .find(|(f, _)| f.key == "directory")
            .map(|(_, i)| i.read(cx).text());
        let pending = match auth::start_sign_in(directory.as_deref()) {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(format!("{e:#}").into());
                cx.notify();
                return;
            }
        };
        self.error = None;
        cx.open_url(&pending.url);
        let task = spawn_io(cx, pending.finish(auth::http()));
        self.signing_in = Some(cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                this.signing_in = None;
                match result {
                    Ok(signed_in) => this.save_sign_in(signed_in, cx),
                    Err(e) => this.error = Some(format!("{e:#}").into()),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn save_sign_in(&mut self, signed_in: SignedIn, cx: &mut Context<Self>) {
        let typed = self.name.read(cx).text().trim().to_string();
        let directory = self
            .fields
            .iter()
            .find(|(f, _)| f.key == "directory")
            .map(|(_, i)| i.read(cx).text().trim().to_string())
            .unwrap_or_default();
        let name = if typed.is_empty() {
            format!("Azure · {}", signed_in.username)
        } else {
            typed
        };
        let mut connection = Connection::new(
            name,
            BackendKind::AzureAccount,
            [
                ("username", signed_in.username.as_str()),
                ("home_tenant", signed_in.home_tenant.as_str()),
                ("directory", directory.as_str()),
            ]
            .into_iter()
            .filter(|(_, v)| !v.is_empty()),
        );
        if let Some((id, _)) = self.editing {
            connection.id = id;
        }
        cx.emit(FormEvent::Saved {
            connection,
            secrets: vec![(auth::REFRESH_TOKEN, signed_in.refresh_token)],
        });
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if self.is_sign_in() {
            self.sign_in(cx);
            return;
        }
        let name = self.name.read(cx).text().trim().to_string();
        if name.is_empty() {
            self.error = Some("Name is required".into());
            cx.notify();
            return;
        }
        let mut options = Vec::new();
        let mut secrets = Vec::new();
        let keep_secrets = self.keeps_secrets();
        for (field, input) in &self.fields {
            let value = input.read(cx).text().trim().to_string();
            if field.required && value.is_empty() && !(field.secret && keep_secrets) {
                self.error = Some(format!("{} is required", field.label).into());
                cx.notify();
                return;
            }
            if value.is_empty() {
                continue;
            }
            if field.secret {
                secrets.push((field.key, value));
            } else {
                options.push((field.key, value));
            }
        }
        let mut connection = Connection::new(
            name,
            self.kind,
            options.iter().map(|(k, v)| (*k, v.as_str())),
        );
        if let Some((id, _)) = self.editing {
            connection.id = id;
        }
        cx.emit(FormEvent::Saved {
            connection,
            secrets,
        });
    }

    /// Fill field `key` from a native file/folder picker. Picking a folder also
    /// suggests a connection name if none was typed yet.
    fn browse(&mut self, key: &'static str, kind: Browse, cx: &mut Context<Self>) {
        let Some(input) = self
            .fields
            .iter()
            .find(|(f, _)| f.key == key)
            .map(|(_, i)| i.clone())
        else {
            return;
        };
        let name_input = self.name.clone();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: kind == Browse::File,
            directories: kind == Browse::Directory,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(paths))) = picked.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            cx.update(|cx| {
                input.update(cx, |i, cx| {
                    i.set_text(path.to_string_lossy().into_owned(), cx)
                });
                if kind == Browse::Directory {
                    name_input.update(cx, |i, cx| {
                        if i.text().is_empty()
                            && let Some(n) = path.file_name()
                        {
                            i.set_text(n.to_string_lossy().into_owned(), cx);
                        }
                    });
                }
            });
        })
        .detach();
    }

    /// Fill the name and backend fields (by OpenDAL key), then focus `focus_key`
    /// (or Name if it isn't a field). Used when the app suggests a connection.
    pub fn prefill(
        &mut self,
        name: &str,
        values: &[(&str, String)],
        focus_key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.name
            .update(cx, |i, cx| i.set_text(name.to_string(), cx));
        for (key, value) in values {
            if let Some((_, input)) = self.fields.iter().find(|(f, _)| f.key == *key) {
                input.update(cx, |i, cx| i.set_text(value.clone(), cx));
            }
        }
        let target = self
            .fields
            .iter()
            .find(|(f, _)| f.key == focus_key)
            .map_or(&self.name, |(_, i)| i);
        window.focus(&target.focus_handle(cx), cx);
        cx.notify();
    }

    /// What signing in does, under the Name field.
    fn render_sign_in_note(&self) -> impl IntoElement {
        let text = if self.signing_in.is_some() {
            "Finish signing in in your browser, then come back here. Cancel stops waiting."
        } else {
            "Your browser opens Microsoft's sign-in page. Afterwards Anjarai lists every \
             subscription, storage account and container you can reach. Your sign-in is \
             kept in the Keychain; Anjarai never sees your password.\n\n\
             Personal Microsoft account (Outlook, Hotmail, Gmail…)? Enter your Azure \
             directory below. It's in the Azure portal under Microsoft Entra ID › \
             Overview › Primary domain."
        };
        div()
            .text_size(px(12.))
            .text_color(theme::subtext())
            .child(text)
    }

    fn labeled(label: impl Into<SharedString>, input: impl IntoElement) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(theme::subtext())
                    .child(label.into()),
            )
            .child(input)
    }
}

impl Render for ConnectionForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Never taller than the window; scroll when a backend has many fields.
        let max_h = window.viewport_size().height - px(48.);
        div()
            .id("connection-form")
            .w(px(460.))
            // Tall enough that the open Backend dropdown (which floats over the
            // form) ends above the Cancel/Save row, even for short forms: title
            // and label above it, the dropdown, a gap, the buttons, padding.
            .min_h(px(90. + POPOVER_MAX_H + 16. + 28. + 20.))
            .max_h(max_h)
            .overflow_y_scroll()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .rounded_lg()
            .border_1()
            .border_color(theme::surface1())
            .bg(theme::base())
            .text_color(theme::text())
            .child(div().text_lg().child(if self.editing.is_some() {
                "Edit connection"
            } else {
                "New connection"
            }))
            .child(Self::labeled("Backend", self.picker.clone()))
            .child(Self::labeled(
                if self.is_sign_in() {
                    "Name · optional"
                } else {
                    "Name"
                },
                self.name.clone(),
            ))
            .when(self.is_sign_in(), |el| el.child(self.render_sign_in_note()))
            .children(self.fields.iter().enumerate().map(|(ix, (field, input))| {
                let row = div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(input.clone()));
                let row = match field.browse {
                    Some(browse) => {
                        let key = field.key;
                        row.child(button(
                            ("browse", ix),
                            "Browse…",
                            true,
                            cx.listener(move |this, _, _, cx| this.browse(key, browse, cx)),
                        ))
                    }
                    None => row,
                };
                let label = if field.secret {
                    format!("{} · stored in Keychain", field.label)
                } else {
                    field.label.to_string()
                };
                Self::labeled(label, row)
            }))
            .when_some(self.error.clone(), |el, e| {
                el.child(div().text_size(px(12.)).text_color(theme::red()).child(e))
            })
            .child(
                div()
                    // Buttons stay at the bottom when the form is taller than its fields.
                    .mt_auto()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(button(
                        "cancel",
                        "Cancel",
                        true,
                        cx.listener(|_, _, _, cx| cx.emit(FormEvent::Cancelled)),
                    ))
                    .child(primary_button(
                        "save",
                        match (self.is_sign_in(), self.signing_in.is_some()) {
                            (true, true) => "Waiting for your browser…",
                            (true, false) if self.editing.is_some() => "Sign in again",
                            (true, false) => "Sign in with Microsoft",
                            (false, _) => "Save",
                        },
                        cx.listener(|this, _, _, cx| this.save(cx)),
                    )),
            )
    }
}
