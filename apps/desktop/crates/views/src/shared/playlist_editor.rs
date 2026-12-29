use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Global, PathPromptOptions, Render,
    SharedString, Task, Window, div,
};
use i18n::t;
use music::{Playlist, Track};
use state::{
    Addition, CoverEdit, Kept, Leaving, Maple, MergePlan, Outcome, Shelf, Toasts, cover_problem,
};
use ui::{ActiveTheme as _, Artwork, Button, Checkbox, Modal, PinKind, Spinner, SwitchRow, Text};
use ui::{Dismiss, FORM_CONTEXT, Field, Form, Input, Submit};

#[derive(Clone)]
pub(crate) enum Edit {
    /// A new playlist holding `addition`.
    Create {
        addition: Addition,
    },
    /// The name and the cover of an owned playlist, and where it is kept.
    Details(Playlist),
    Delete(Playlist),
    /// Puts the songs of `from` into `into` and deletes `from`, once the listener has seen the
    /// numbers and ticked that it goes.
    Merge {
        from: Playlist,
        into: Playlist,
    },
    Again {
        playlist: Playlist,
        track: Box<Track>,
        leaving: Option<Leaving>,
    },
}

pub(crate) struct PlaylistEditor {
    edit: Option<Edit>,
    name: Entity<Input>,
    /// What saving does to the cover, which the preview already shows.
    cover: CoverEdit,
    picking: Option<Task<()>>,
    /// Where the playlist is to be kept, as the switches show it.
    kept: Kept,
    /// What the merge on show would do, once it is counted, or that it cannot be.
    plan: Option<Result<MergePlan, ()>>,
    counting: Option<Task<()>>,
    /// The listener agreed that the merged playlist is deleted.
    agreed: bool,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
}

struct Installed(Entity<PlaylistEditor>);

impl Global for Installed {}

impl PlaylistEditor {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let editor = cx.new(|cx| Self {
                edit: None,
                name: cx.new(|cx| Input::new("playlist-name-placeholder", cx)),
                cover: CoverEdit::Keep,
                picking: None,
                kept: Kept {
                    online: false,
                    uploads: false,
                },
                plan: None,
                counting: None,
                agreed: false,
                focus: cx.focus_handle(),
                restore: None,
            });
            cx.set_global(Installed(editor));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn open(edit: Edit, window: &mut Window, cx: &mut App) {
        let editor = Self::entity(cx);
        editor.update(cx, |this, cx| this.show(edit, window, cx));
    }

    fn show(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &edit {
            Edit::Details(playlist) => playlist.name.clone(),
            _ => String::new(),
        };
        self.restore = window.focused(cx);
        self.cover = CoverEdit::Keep;
        self.picking = None;
        // a new playlist starts out in the streaming account while there is one
        self.kept = match &edit {
            Edit::Details(playlist) => Kept::of(playlist),
            _ => Kept {
                online: Maple::global(cx).session.read(cx).authenticated(),
                uploads: false,
            },
        };
        self.agreed = false;
        self.plan = None;
        self.counting = match &edit {
            Edit::Merge { from, into } => Some(self.count(from, into, cx)),
            _ => None,
        };
        self.name.update(cx, |input, cx| input.set_text(name, cx));
        match plain(&edit) {
            true => window.focus(&self.focus, cx),
            false => self.name.update(cx, |input, cx| input.focus(window, cx)),
        }
        self.edit = Some(edit);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.picking = None;
        self.counting = None;
        if let Some(focus) = self.restore.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// Asks for a picture and shows it in the preview once it passes a quick check. A file
    /// that fails says why in a toast and leaves the cover as it was.
    fn choose_cover(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        self.picking = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let checked = cx
                .background_spawn({
                    let path = path.clone();
                    async move { music::cover::check_file(&path) }
                })
                .await;
            this.update(cx, |this, cx| {
                match checked {
                    Ok(()) => this.cover = CoverEdit::Replace(path),
                    Err(unusable) => Toasts::show(Outcome::Failed, cover_problem(unusable), cx),
                }
                this.picking = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Counts what a merge would do, for the dialog to say before anything happens.
    fn count(&self, from: &Playlist, into: &Playlist, cx: &mut Context<Self>) -> Task<()> {
        let library = Maple::global(cx).library.read(cx);
        let counted = library.plan_merge(&from.id, &into.id, cx);
        cx.spawn(async move |this, cx| {
            let plan = counted.await.map_err(|error| {
                log::warn!("playlist: cannot count a merge: {error:#}");
            });
            this.update(cx, |this, cx| {
                this.plan = Some(plan);
                cx.notify();
            })
            .ok();
        })
    }

    fn keep(&mut self, kept: Kept, cx: &mut Context<Self>) {
        self.kept = kept;
        cx.notify();
    }

    fn remove_cover(&mut self, cx: &mut Context<Self>) {
        self.cover = CoverEdit::Remove;
        cx.notify();
    }

    /// The cover the preview shows: the picked file, nothing once removed, and otherwise the
    /// playlist's current cover as the library knows it.
    fn preview(&self, playlist: &Playlist, cx: &App) -> Option<SharedString> {
        match &self.cover {
            CoverEdit::Replace(path) => Some(format!("file://{}", path.display()).into()),
            CoverEdit::Remove => None,
            CoverEdit::Keep => Maple::global(cx)
                .library
                .read(cx)
                .playlist(&playlist.id)
                .unwrap_or(playlist)
                .cover
                .clone()
                .map(Into::into),
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A new playlist needs a name: stay open rather than close having made nothing.
        if matches!(self.edit, Some(Edit::Create { .. }))
            && self.name.read(cx).text().trim().is_empty()
        {
            return;
        }
        if matches!(self.edit, Some(Edit::Merge { .. })) && !self.mergeable() {
            return;
        }
        let Some(edit) = self.edit.take() else {
            return;
        };
        self.counting = None;
        if let Some(focus) = self.restore.take() {
            window.focus(&focus, cx);
        }
        let name = self.name.read(cx).text().trim().to_owned();
        let library = Maple::global(cx).library.clone();

        match edit {
            Edit::Create { addition } => library.update(cx, |library, cx| {
                library.create_playlist(name, addition, self.kept, cx);
            }),
            Edit::Details(playlist) => {
                let renamed = (!name.is_empty() && name != playlist.name).then_some(name);
                let cover = std::mem::replace(&mut self.cover, CoverEdit::Keep);
                let kept = self.kept;
                library.update(cx, |library, cx| {
                    library.edit_playlist(playlist.id, renamed, cover, kept, cx);
                })
            }
            Edit::Delete(playlist) => library.update(cx, |library, cx| {
                library.delete_playlist(playlist.id, cx);
            }),
            Edit::Merge { from, into } => library.update(cx, |library, cx| {
                library.merge_playlists(from.id, into.id, cx);
            }),
            Edit::Again {
                playlist,
                track,
                leaving,
            } => library.update(cx, |library, cx| match leaving {
                Some(leaving) => library.move_to_playlist(playlist.id, *track, leaving, cx),
                None => library.add_to_playlist(playlist.id, *track, cx),
            }),
        }
        cx.notify();
    }

    /// Whether the merge on show can start: it is counted, it fits, and the listener agreed that
    /// the merged playlist goes, unless it has to stay anyway.
    fn mergeable(&self) -> bool {
        matches!(&self.plan, Some(Ok(plan)) if !plan.too_many && (plan.stuck > 0 || self.agreed))
    }
}

fn plain(edit: &Edit) -> bool {
    matches!(
        edit,
        Edit::Delete(_) | Edit::Merge { .. } | Edit::Again { .. }
    )
}

/// A line of small muted text a screen reader reads as it stands.
fn note(id: &'static str, text: SharedString, cx: &App) -> AnyElement {
    let theme = *cx.theme();
    div()
        .id(id)
        .role(Role::Label)
        .aria_value(text.clone())
        .text_size(theme.text(Text::Small))
        .text_color(theme.muted_foreground)
        .child(text)
        .into_any_element()
}

/// One number of a merge with what it counts before it.
fn tally(id: &'static str, label: SharedString, value: SharedString, cx: &App) -> AnyElement {
    let theme = *cx.theme();
    div()
        .id(id)
        .role(Role::Label)
        .aria_label(label.clone())
        .aria_value(value.clone())
        .flex()
        .justify_between()
        .gap_4()
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_color(theme.muted_foreground)
                .child(label),
        )
        .child(div().flex_none().child(value))
        .into_any_element()
}

impl PlaylistEditor {
    /// The playlist's name as a form of one field. Enter and Escape go on to the dialog around it.
    fn name_form(&self, cx: &App) -> Form {
        Form::new("playlist-name-form").field(Field::new(&self.name, cx))
    }

    /// Whether the playlist is in the streaming account, and whether its files go there too. A
    /// playlist that follows rules stays where its rules are.
    fn switches(&self, edit: &Edit, cx: &mut Context<Self>) -> Option<Div> {
        let was_online = match edit {
            Edit::Create { .. } => false,
            Edit::Details(playlist) if !playlist.read_only => Kept::of(playlist).online,
            _ => return None,
        };
        let session = Maple::global(cx).session.read(cx);
        let signed_in = session.authenticated();
        let sends_files = session.capabilities_of(Shelf::Streaming).file_uploads;
        let Kept { online, uploads } = self.kept;
        let detail = match (online || signed_in, was_online && !online) {
            (false, _) => t!("playlist-keep-online-signed-out"),
            (true, true) => t!("playlist-goes-offline"),
            (true, false) => t!("playlist-keep-online-detail"),
        };
        let keep = SwitchRow::new("playlist-keep-online", t!("playlist-keep-online"), online)
            .detail(detail)
            .bare()
            .disabled(!signed_in)
            .on_click(cx.listener(move |this, _, _, cx| {
                let online = !online;
                let uploads = uploads && online;
                this.keep(Kept { online, uploads }, cx);
            }));
        let send = SwitchRow::new(
            "playlist-upload-files",
            t!("playlist-upload-files"),
            uploads,
        )
        .detail(t!("playlist-upload-files-detail"))
        .bare()
        .disabled(!signed_in || !online)
        .on_click(cx.listener(move |this, _, _, cx| {
            let uploads = !uploads;
            this.keep(Kept { online, uploads }, cx);
        }));
        Some(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(keep)
                .when(sends_files, |rows| rows.child(send)),
        )
    }

    /// What the merge does, in numbers, and the tick without which the red button stays off.
    fn merge(&self, from: &Playlist, into: &Playlist, cx: &mut Context<Self>) -> Div {
        let theme = *cx.theme();
        let body = div().flex().flex_col().gap_2();
        let plan = match self.plan {
            None => {
                return body
                    .h(theme.metrics.list_row * 2.)
                    .items_center()
                    .justify_center()
                    .child(Spinner::new("merge-counting"));
            }
            Some(Err(())) => {
                return body.child(note("merge-failed", t!("playlist-merge-failed"), cx));
            }
            Some(Ok(plan)) => plan,
        };
        let online = |playlist: &Playlist| !Shelf::of(&playlist.id).local();
        let body = body
            .child(tally(
                "merge-added",
                t!("playlist-merge-added"),
                plan.added.to_string().into(),
                cx,
            ))
            .child(tally(
                "merge-skipped",
                t!("playlist-merge-skipped"),
                plan.skipped.to_string().into(),
                cx,
            ))
            .child(tally(
                "merge-after",
                t!("playlist-merge-after", name = &into.name),
                t!("playlist-merge-songs", count = plan.after),
                cx,
            ));
        if plan.too_many {
            return body.child(note("merge-too-many", t!("playlist-merge-too-many"), cx));
        }
        if plan.stuck > 0 {
            let stays = t!(
                "playlist-merge-stuck",
                count = plan.stuck,
                name = &from.name
            );
            return body.child(note("merge-stuck", stays, cx));
        }
        body.when(online(from), |body| {
            body.child(note("merge-lost", t!("playlist-merge-lost"), cx))
        })
        .when(online(from) && !online(into), |body| {
            let gone = t!("playlist-merge-offline", name = &into.name);
            body.child(note("merge-offline", gone, cx))
        })
        .child(
            Checkbox::new("merge-agreed", self.agreed)
                .label(t!("playlist-merge-delete", name = &from.name))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.agreed = !this.agreed;
                    cx.notify();
                })),
        )
    }

    /// The cover preview with its buttons beside the name field. The cover buttons show only
    /// where the provider takes a cover.
    fn details(&self, playlist: &Playlist, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let covers = Maple::global(cx)
            .session
            .read(cx)
            .capabilities_of(Shelf::of(&playlist.id))
            .playlist_covers;
        let removable = self.cover != CoverEdit::Remove;
        div()
            .flex()
            .gap(theme.metrics.pad)
            .child(
                Artwork::new(self.preview(playlist, cx))
                    .size(theme.metrics.cover)
                    .corner_radius(theme.radius)
                    .fallback(PinKind::Playlist.icon())
                    .flex_none(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .child(self.name_form(cx))
                    .when(covers, |column| {
                        column.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap_2()
                                .child(
                                    Button::new("choose-playlist-cover")
                                        .outline()
                                        .small()
                                        .icon("icons/image.svg")
                                        .label(t!("playlist-cover-choose"))
                                        .disabled(self.picking.is_some())
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.choose_cover(cx)),
                                        ),
                                )
                                .when(removable, |row| {
                                    row.child(
                                        Button::new("remove-playlist-cover")
                                            .ghost()
                                            .small()
                                            .icon("icons/image-off.svg")
                                            .label(t!("playlist-cover-remove"))
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.remove_cover(cx)),
                                            ),
                                    )
                                }),
                        )
                    }),
            )
    }
}

impl Render for PlaylistEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(edit) = self.edit.clone() else {
            return div().into_any_element();
        };
        let theme = *cx.theme();
        // a merge deletes a playlist too, unless one of its songs keeps it
        let stuck = matches!(&self.plan, Some(Ok(plan)) if plan.stuck > 0);
        let merging = matches!(edit, Edit::Merge { .. });
        let deleting = matches!(edit, Edit::Delete(_)) || (merging && !stuck);
        let asking = plain(&edit);
        let title = match &edit {
            Edit::Create { .. } => t!("playlist-create-title"),
            Edit::Details(_) => t!("playlist-edit-title"),
            Edit::Delete(_) => t!("playlist-delete-title"),
            Edit::Merge { into, .. } => t!("playlist-merge-title", name = &into.name),
            Edit::Again { .. } => t!("playlist-again-title"),
        };
        // A blank new playlist can come from an M3U file instead, which the local shelf reads.
        let import =
            matches!(&edit, Edit::Create { addition, .. } if addition.is_empty()).then(|| {
                Button::new("import-playlist")
                    .ghost()
                    .small()
                    .icon("icons/file-music.svg")
                    .label(t!("menu-import-playlist"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close(window, cx);
                        crate::shared::local::import_playlist(cx);
                    }))
            });
        let blank =
            matches!(edit, Edit::Create { .. }) && self.name.read(cx).text().trim().is_empty();
        let blocked = blank || (merging && !self.mergeable());
        let switches = self.switches(&edit, cx);
        let detail = match &edit {
            Edit::Delete(playlist) => Some(t!("confirm-delete-named", name = &playlist.name)),
            Edit::Again { playlist, .. } => {
                Some(t!("playlist-again-confirm", name = &playlist.name))
            }
            _ => None,
        };

        div()
            .absolute()
            .inset_0()
            .key_context(FORM_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            }))
            .on_action(cx.listener(move |this, _: &Submit, window, cx| {
                cx.stop_propagation();
                // Enter alone must not delete a playlist for good
                if !merging {
                    this.apply(window, cx);
                }
            }))
            .child(
                Modal::new("playlist-editor", title)
                    .w(theme.metrics.cover * 2.8)
                    .when_some(detail, Modal::detail)
                    .when_some(import, Modal::trailing)
                    .map(|modal| match &edit {
                        Edit::Details(playlist) => modal.child(self.details(playlist, cx)),
                        Edit::Merge { from, into } => modal.child(self.merge(from, into, cx)),
                        _ if asking => modal,
                        _ => modal.child(self.name_form(cx)),
                    })
                    .when_some(switches, Modal::child)
                    .action(
                        Button::new("cancel-playlist-edit")
                            .ghost()
                            .label(t!("common-cancel"))
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .action(
                        Button::new("apply-playlist-edit")
                            .when_else(
                                deleting,
                                |button| button.destructive(),
                                |button| button.primary(),
                            )
                            .disabled(blocked)
                            .label(match &edit {
                                Edit::Delete(_) => t!("common-delete"),
                                Edit::Merge { .. } if stuck => t!("playlist-merge-only"),
                                Edit::Merge { .. } => t!("playlist-merge-apply"),
                                Edit::Again { .. } => t!("playlist-again-add"),
                                _ => t!("common-save"),
                            })
                            .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
                    )
                    .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .into_any_element()
    }
}
