use std::path::Path;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, Context, FontWeight, SharedString, div, px};
use i18n::t;
use music::folders::FolderSelection;
use music::{AccountChoices, SignIn, StoredAccount};
use state::{LocalFolder, Maple, Outcome, Scan, SessionState, Toasts};
use ui::{
    ActiveTheme as _, Avatar, Button, Initials, Menu, MenuItem, Modal, Popover, Skeleton, Text,
};

use super::{Group, SettingsView, Slot};
use crate::shared::confirm::{Confirm, Kind};
use crate::shared::device_code::device_code;
use crate::shared::popups::{AccountPicker, CookiePrompt};
use crate::shared::text;

/// How many buttons tall the sign-in choice stands, however few it lists.
const CHOICES: f32 = 3.;
/// The key of the Add account button's popover among the page's popovers.
const ADD_ACCOUNT: &str = "add-account";
/// How wide the account card's picture draws.
const PICTURE: gpui::Pixels = px(64.);
const ROW_PICTURE: gpui::Pixels = px(32.);

/// Which sign-in methods the account card offers. Anonymous never appears there, and a stored
/// account is asked for nothing.
fn offered(method: &SignIn, stored: bool) -> bool {
    match method {
        SignIn::Default | SignIn::Secret => !stored,
        SignIn::Anonymous | SignIn::Channel | SignIn::Path(_) => false,
    }
}

impl SettingsView {
    /// The Account page: the YouTube Music card above, then the music folders on this computer.
    pub(super) fn accounts_groups(&self) -> Vec<Group> {
        vec![Group::new("nav-local", "icons/monitor.svg").rows([Slot::Folders])]
    }

    /// The YouTube Music account card: the picture and name of whoever is signed in with their
    /// Premium or Free badge, and the buttons to switch account, sign out, sign in as a guest
    /// would, or paste cookies by hand. A sign-in in flight shows Cancel in their place.
    pub(super) fn profile(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let session = self.session.read(cx);
        let provider = session
            .providers()
            .find(|info| info.active)
            .or_else(|| session.providers().next());
        let waiting = provider.as_ref().is_some_and(|info| info.pending);
        let error = provider.as_ref().and_then(|info| info.error.clone());
        let pending = session.is_pending();
        let (name, detail, picture) = match session.state() {
            SessionState::SignedIn(profile) if session.authenticated() => (
                profile.display_name.clone().into(),
                t!("settings-profile-signed-in"),
                match &profile.avatar {
                    Some(avatar) => Avatar::new(Some(avatar.clone()))
                        .size(PICTURE)
                        .into_any_element(),
                    None => Initials::new(profile.display_name.clone(), PICTURE).into_any_element(),
                },
            ),
            SessionState::SignedIn(_) | SessionState::SignedOut => (
                t!("login-guest-title"),
                t!("settings-profile-guest"),
                Initials::new(t!("login-guest-title"), PICTURE).into_any_element(),
            ),
            _ => (
                SharedString::default(),
                SharedString::default(),
                Skeleton::new().size(PICTURE).circle().into_any_element(),
            ),
        };
        let signed_in = session.authenticated();
        let badge = match (signed_in, session.premium()) {
            (true, Some(true)) => Some((t!("settings-profile-premium"), true)),
            (true, Some(false)) => Some((t!("settings-profile-free"), false)),
            _ => None,
        };

        let slug = provider.as_ref().map(|info| info.slug);
        let buttons = provider.map(|info| {
            let (slug, label, options, web_sign_in) =
                (info.slug, info.name, info.options, info.web_sign_in);
            let mut buttons: Vec<AnyElement> = Vec::new();
            match (waiting, signed_in) {
                (true, _) => buttons.push(self.cancel_button("account", cx)),
                (false, true) => {
                    buttons.push(
                        Button::new("account-switch")
                            .label(t!("settings-switch-account"))
                            .icon("icons/arrow-right-left.svg")
                            .small()
                            .outline()
                            .disabled(pending)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.session
                                    .update(cx, |session, cx| session.switch_channel(slug, cx))
                            }))
                            .into_any_element(),
                    );
                    buttons.push(
                        Button::new("account-sign-out")
                            .label(t!("settings-sign-out"))
                            .icon("icons/log-out.svg")
                            .small()
                            .ghost()
                            .tint(theme.muted_foreground)
                            .disabled(pending)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.session
                                    .update(cx, |session, cx| session.forget(slug, cx));
                            }))
                            .into_any_element(),
                    );
                }
                (false, false) => {
                    let signin = options.clone();
                    buttons.push(
                        Button::new("account-sign-in")
                            .label(t!("settings-sign-in"))
                            .small()
                            .primary()
                            .disabled(pending)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.start_sign_in(slug, label, &signin, web_sign_in, cx)
                            }))
                            .into_any_element(),
                    )
                }
            }
            let add = (!waiting).then(|| {
                Popover::new(ADD_ACCOUNT, self.popovers.clone())
                    .button(
                        Button::new("account-add")
                            .label(t!("settings-add-account"))
                            .icon("icons/plus.svg")
                            .small()
                            .outline()
                            .disabled(pending),
                    )
                    .menu(
                        Menu::new("account-add-menu")
                            .item(
                                MenuItem::new(
                                    "add-account-sign-in",
                                    t!("login-sign-in", provider = label),
                                )
                                .icon("icons/youtubemusic-light.svg")
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.popovers.close();
                                        this.start_sign_in(slug, label, &options, web_sign_in, cx)
                                    },
                                )),
                            )
                            .item(
                                MenuItem::new("add-account-cookies", t!("login-connect-cookies"))
                                    .icon("icons/clipboard-paste.svg")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.popovers.close();
                                        this.start_manual(slug, label, cx)
                                    })),
                            ),
                    )
                    .into_any_element()
            });
            let row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .children(buttons);
            (row, add)
        });
        let (buttons, add) = match buttons {
            Some((row, add)) => (Some(row), add),
            None => (None, None),
        };
        let card = div()
            .id("settings-account-card")
            .role(Role::Group)
            .aria_label(t!("settings-group-account"))
            .flex()
            .items_center()
            .gap_4()
            .child(div().flex_none().child(picture))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(match name.is_empty() {
                                true => Skeleton::new().w(px(140.)).h(px(14.)).into_any_element(),
                                false => ui::spoken("settings-profile-name", name)
                                    .text_size(theme.text(Text::Large))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .into_any_element(),
                            })
                            .children(
                                badge.map(|(label, premium)| badge_pill(label, premium, &theme)),
                            )
                            .children(signed_in.then(|| {
                                ui::spoken("settings-account-active", t!("settings-account-active"))
                                    .flex_none()
                                    .px_2()
                                    .rounded_full()
                                    .border_1()
                                    .border_color(theme.border)
                                    .text_size(theme.text(Text::Small))
                                    .text_color(theme.muted_foreground)
                            })),
                    )
                    .child(
                        ui::spoken("settings-profile-account", detail)
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    )
                    .children(error.map(|error| {
                        ui::spoken(
                            "settings-account-error",
                            crate::shared::trouble::short(&error),
                        )
                        .text_size(theme.text(Text::Small))
                        .text_color(theme.danger)
                    }))
                    .children(buttons.map(|buttons| div().mt_1().child(buttons))),
            );
        let others = slug.and_then(|slug| self.other_accounts(slug, cx));
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(card)
            .children(others)
            .children(add)
    }

    /// The "Other accounts" list under the active card: each stored account that is not active
    /// with its picture, name, Premium or Free badge, a Switch to button and a menu to remove it.
    fn other_accounts(&self, slug: &'static str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = *cx.theme();
        let others: Vec<StoredAccount> = self
            .session
            .read(cx)
            .accounts(slug)
            .into_iter()
            .filter(|account| !account.active)
            .collect();
        if others.is_empty() {
            return None;
        }
        let pending = self.session.read(cx).is_pending();
        let count = others.len();
        let rows = others.into_iter().enumerate().map(|(index, account)| {
            let id = account.id.clone();
            let key = self.account_key(&id);
            let switch_id = id.clone();
            let remove_id = id.clone();
            let name = SharedString::from(account.name.clone());
            let picture = match &account.avatar {
                Some(avatar) => Avatar::new(Some(avatar.clone()))
                    .size(ROW_PICTURE)
                    .into_any_element(),
                None => Initials::new(account.name.clone(), ROW_PICTURE).into_any_element(),
            };
            let badge = account.premium.map(|premium| match premium {
                true => (t!("settings-profile-premium"), true),
                false => (t!("settings-profile-free"), false),
            });
            div()
                .id(SharedString::from(format!("account-row-{id}")))
                .role(Role::ListItem)
                .aria_label(name.clone())
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .flex()
                .items_center()
                .gap_3()
                .h(theme.metrics.list_row)
                .child(div().flex_none().child(picture))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(name))
                        .children(account.detail.map(|detail| {
                            div()
                                .truncate()
                                .text_color(theme.muted_foreground)
                                .text_size(theme.text(Text::Small))
                                .child(SharedString::from(detail))
                        })),
                )
                .children(badge.map(|(label, premium)| badge_pill(label, premium, &theme)))
                .child(
                    Button::new(SharedString::from(format!("account-switch-to-{id}")))
                        .label(t!("settings-switch-to"))
                        .icon("icons/arrow-right-left.svg")
                        .small()
                        .outline()
                        .disabled(pending)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.session.update(cx, |session, cx| {
                                session.switch_account(slug, &switch_id, cx)
                            })
                        })),
                )
                .child(
                    Popover::new(key, self.popovers.clone())
                        .button(
                            Button::new(SharedString::from(format!("account-more-{id}")))
                                .ghost()
                                .icon("icons/ellipsis-vertical.svg")
                                .size_8()
                                .px_0()
                                .tooltip("settings-account-more")
                                .tint(theme.muted_foreground),
                        )
                        .menu(
                            Menu::new(SharedString::from(format!("account-menu-{id}"))).item(
                                MenuItem::new("account-remove", t!("settings-account-remove"))
                                    .icon("icons/trash-2.svg")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.popovers.close();
                                        this.session.update(cx, |session, cx| {
                                            session.remove_account(slug, &remove_id, cx)
                                        })
                                    })),
                            ),
                        ),
                )
                .into_any_element()
        });
        Some(
            div()
                .flex()
                .flex_col()
                .child(
                    ui::spoken("settings-other-accounts", t!("settings-other-accounts"))
                        .text_color(theme.muted_foreground)
                        .text_size(theme.text(Text::Small))
                        .mb_1(),
                )
                .child(
                    div()
                        .id("settings-other-accounts-list")
                        .role(Role::List)
                        .aria_label(t!("settings-other-accounts"))
                        .flex()
                        .flex_col()
                        .children(rows),
                )
                .into_any_element(),
        )
    }

    /// A popover key for one account menu. Keys are static, so each account id is leaked once
    /// and remembered; the set is as small as the user's account list.
    fn account_key(&self, id: &str) -> &'static str {
        self.account_keys
            .borrow_mut()
            .entry(id.to_string())
            .or_insert_with(|| Box::leak(format!("account-menu-{id}").into_boxed_str()))
    }

    /// The music folders page's list: one row per watched folder with its path, song count,
    /// Rescan and Remove, then the Add folder button and how the last scan went.
    pub(super) fn folders(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let folders = self.session.read(cx).local_folders();

        let add = Button::new("add-local-folder")
            .label(t!("settings-add-folder"))
            .icon("icons/folder-plus.svg")
            .small()
            .primary()
            .on_click(cx.listener(|this, _, _, cx| this.add_folder(cx)));

        let scan = Scan::global(cx).read(cx);
        let scanning = scan.progress();
        // Until the walk is over there is no total to be a fraction of, and on a network share
        // that is the longest part, so it says so rather than showing nothing.
        let note = match (scanning, scan.done()) {
            (Some(progress), _) => Some(match progress.percent() {
                Some(percent) => t!("unit-percent", value = percent),
                None => t!("settings-scan-walking"),
            }),
            (None, Some(took)) => Some(t!("settings-scan-done", seconds = text::lapsed(took))),
            (None, None) => None,
        };

        let count = folders.len();
        let busy = scanning.is_some();
        let items = folders
            .into_iter()
            .enumerate()
            .map(|(index, folder)| Self::local_folder_item((index, count), folder, busy, cx))
            .collect::<Vec<_>>();
        let list = (!items.is_empty()).then(|| {
            div()
                .id("local-folders")
                .role(Role::List)
                .aria_label(t!("settings-music-folders"))
                .flex()
                .flex_col()
                .children(items)
        });
        let empty = list.is_none().then(|| {
            ui::spoken("local-folders-empty", t!("settings-local-folder-none"))
                .flex()
                .items_center()
                .h(theme.metrics.list_row)
                .text_color(theme.muted_foreground)
        });

        div()
            .flex()
            .flex_col()
            .children(list)
            .children(empty)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .h(theme.metrics.list_row)
                    .child(add)
                    .child(div().flex_1())
                    .children(note.map(|note| {
                        ui::spoken("local-folders-scan", note)
                            .flex_none()
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Label))
                    })),
            )
            .into_any_element()
    }

    /// One watched folder, placed by its index and the list's length: its path with a button
    /// that opens it in the file manager, how many songs it holds and which subfolders count,
    /// and the buttons that scan it again and stop watching it.
    fn local_folder_item(
        (index, count): (usize, usize),
        folder: LocalFolder,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let path = folder.path.display().to_string();
        let detail = match (&folder.selection, folder.songs) {
            (FolderSelection::Only(only), Some(songs)) => Some(t!(
                "settings-folder-songs-only",
                songs = songs,
                folders = only.len()
            )),
            (FolderSelection::Only(only), None) => {
                Some(t!("settings-folder-only", folders = only.len()))
            }
            (FolderSelection::Whole, Some(songs)) => {
                Some(t!("settings-folder-songs", songs = songs))
            }
            (FolderSelection::Whole, None) => None,
        };

        div()
            .id(SharedString::from(format!("local-folder-item-{path}")))
            .role(Role::ListItem)
            .aria_label(path.clone())
            .aria_position_in_set(index + 1)
            .aria_size_of_set(count)
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .h(theme.metrics.list_row)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(SharedString::from(path.clone())),
                    )
                    .child(
                        Button::new(SharedString::from(format!("open-local-folder-{path}")))
                            .ghost()
                            .icon("icons/folder-open.svg")
                            .size_8()
                            .px_0()
                            .flex_none()
                            .tooltip("settings-open-folder")
                            .tint(theme.muted_foreground)
                            .on_click({
                                let path = path.clone();
                                move |_, _, cx| {
                                    if let Err(error) = open::that_detached(&path) {
                                        log::warn!("settings: cannot open {path}: {error}");
                                        Toasts::about(
                                            Outcome::Failed,
                                            "toast-open-failed",
                                            path.clone(),
                                            cx,
                                        );
                                    }
                                }
                            }),
                    ),
            )
            .children(detail.map(|detail| {
                ui::spoken(
                    SharedString::from(format!("local-folder-songs-{path}")),
                    detail,
                )
                .flex_none()
                .text_color(theme.muted_foreground)
                .text_size(theme.text(Text::Small))
            }))
            .child(
                Button::new(SharedString::from(format!("rescan-local-folder-{path}")))
                    .label(t!("settings-rescan"))
                    .map(|button| match busy {
                        true => button.leading(ui::Spinner::new(SharedString::from(format!(
                            "rescanning-local-folder-{path}"
                        )))),
                        false => button.icon("icons/rotate-cw.svg"),
                    })
                    .small()
                    .outline()
                    .disabled(busy)
                    .on_click({
                        let root = folder.path.clone();
                        cx.listener(move |this, _, _, cx| this.rescan_local_folder(&root, cx))
                    }),
            )
            .child(
                Button::new(SharedString::from(format!("remove-local-folder-{path}")))
                    .ghost()
                    .icon("icons/trash-2.svg")
                    .size_8()
                    .px_0()
                    .tooltip("settings-remove-folder")
                    .tint(theme.muted_foreground)
                    .on_click({
                        let root = folder.path;
                        move |_, _, cx| {
                            let root = root.clone();
                            let name = root.display().to_string();
                            Confirm::ask(
                                Kind::RemoveLocalFolder(name.into()),
                                move |cx| {
                                    Maple::global(cx).library.clone().update(cx, |library, cx| {
                                        library.remove_local_folder(root, cx)
                                    })
                                },
                                cx,
                            );
                        }
                    }),
            )
            .into_any_element()
    }

    pub(super) fn rescan_local_folder(&mut self, root: &Path, cx: &mut Context<Self>) {
        Scan::global(cx).update(cx, |scan, _| scan.asked());
        self.session
            .update(cx, |session, cx| session.rescan_local_folder(root, cx));
    }

    /// The button that stops a sign-in in flight.
    fn cancel_button(&self, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        Button::new(SharedString::from(format!("cancel-{id}")))
            .label(t!("common-cancel"))
            .small()
            .outline()
            .on_click(cx.listener(|this, _, _, cx| this.abandon(cx)))
            .into_any_element()
    }

    /// Starts a sign-in the way the provider asks for it. One method goes straight through,
    /// anything with a choice to make puts
    /// the choice up in a dialog.
    pub(super) fn start_sign_in(
        &mut self,
        slug: &'static str,
        provider: &'static str,
        options: &[SignIn],
        web_sign_in: bool,
        cx: &mut Context<Self>,
    ) {
        let methods: Vec<&SignIn> = options
            .iter()
            .filter(|option| offered(option, false))
            .collect();
        let buttons: usize = methods
            .iter()
            .map(|method| method_count(method, web_sign_in))
            .sum();
        match methods.as_slice() {
            [SignIn::Secret] if buttons == 1 => self.start_manual(slug, provider, cx),
            [method] if buttons == 1 => {
                let method = (*method).clone();
                self.session
                    .update(cx, |session, cx| session.sign_in(slug, method, cx));
            }
            [] => {}
            _ => {
                self.sign_in_for = Some((slug, provider));
                cx.notify();
            }
        }
    }

    /// Closes the dialog that is up, topmost first, the way clicking outside it does. A
    /// prompt a sign-in raised takes the sign-in down with it. Returns false when no dialog
    /// was up.
    pub(super) fn close_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        if self.close_wizard(cx) {
            return true;
        }
        if self.deleting_theme.is_some() {
            self.close_theme_delete(cx);
            return true;
        }
        if self.scrobble_prompt.is_some() {
            self.close_scrobble(cx);
            return true;
        }
        let prompted = matches!(
            self.session.read(cx).state(),
            SessionState::Authorizing(Some(_))
        );
        if prompted {
            self.abandon(cx);
            return true;
        }
        if self.sign_in_for.is_some() {
            self.close_sign_in(cx);
            return true;
        }
        false
    }

    pub(super) fn close_sign_in(&mut self, cx: &mut Context<Self>) {
        self.sign_in_for = None;
        self.sign_in_running = false;
        cx.notify();
    }

    /// The choice of sign-in methods, for a provider that has more than one. The buttons are
    /// the same ones the card used to carry.
    pub(super) fn sign_in_prompt(
        &self,
        slug: &'static str,
        provider: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = *cx.theme();
        let pending = self.session.read(cx).is_pending();
        let options = self
            .session
            .read(cx)
            .providers()
            .find(|info| info.slug == slug)
            .map(|info| info.options)
            .unwrap_or_default();
        let web_sign_in = self
            .session
            .read(cx)
            .providers()
            .find(|info| info.slug == slug)
            .is_some_and(|info| info.web_sign_in);
        let buttons = options
            .into_iter()
            .filter(|option| offered(option, false))
            .flat_map(|method| {
                self.method_buttons(slug, provider, method, web_sign_in, pending, cx)
            });

        Modal::new(
            "settings-sign-in-prompt",
            t!("login-choose-title", provider = provider),
        )
        .w(px(420.))
        .close_button()
        .detail(t!("login-choose-detail", provider = provider))
        .child(
            div()
                .flex()
                .flex_col()
                .justify_center()
                .gap_3()
                .w_full()
                .min_h(theme.metrics.control * CHOICES)
                .children(buttons.map(|button| div().w_full().child(button))),
        )
        .on_dismiss(cx.listener(|this, _, _, cx| this.close_sign_in(cx)))
    }

    pub(super) fn abandon(&mut self, cx: &mut Context<Self>) {
        self.clear_secret(cx);
        self.session
            .update(cx, |session, cx| session.cancel_sign_in(cx));
    }

    pub(super) fn start_manual(
        &mut self,
        slug: &'static str,
        provider: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.manual_secret = Some((slug, provider));
        let hint = CookiePrompt::hint();
        self.secret.update(cx, |input, cx| input.set_hint(hint, cx));
        self.session
            .update(cx, |session, cx| session.sign_in_with_cookies(slug, cx));
    }

    pub(super) fn clear_secret(&mut self, cx: &mut Context<Self>) {
        self.manual_secret = None;
        self.secret.update(cx, |input, cx| input.set_text("", cx));
    }

    pub(super) fn submit_secret(&mut self, cx: &mut Context<Self>) {
        let text = self.secret.read(cx).text().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.clear_secret(cx);
        self.session
            .update(cx, |session, cx| session.submit_input(text, cx));
    }

    /// The code a device sign-in is waiting on. Closing the dialog cancels the sign-in.
    pub(super) fn code_prompt(
        &self,
        code: String,
        url: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        Modal::new("settings-code-prompt", t!("login-device-code", url = &url))
            .w(px(420.))
            .close_button()
            .detail(t!("login-authorizing"))
            .child(device_code(code, cx))
            .action(
                Button::new("settings-cancel-code")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.abandon(cx))),
            )
            .on_dismiss(cx.listener(|this, _, _, cx| this.abandon(cx)))
    }

    pub(super) fn secret_prompt(
        &self,
        provider: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        CookiePrompt::new(provider, self.secret.clone())
            .on_submit(cx.listener(|this, _, _, cx| this.submit_secret(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| this.abandon(cx)))
    }

    /// The buttons that start one sign-in method. A cookie sign-in yields the browser window
    /// only where a backend can draw one, and always the manual paste beside it.
    pub(super) fn method_buttons(
        &self,
        slug: &'static str,
        provider: &'static str,
        method: SignIn,
        web_sign_in: bool,
        pending: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut buttons = Vec::new();
        let manual = matches!(method, SignIn::Secret);
        if !manual || web_sign_in {
            buttons.push(
                self.method_button(slug, provider, method, pending, cx)
                    .into_any_element(),
            );
        }
        if manual {
            buttons.push(
                Button::new(SharedString::from(format!("connect-{slug}-cookies-manual")))
                    .label(t!("login-connect-cookies"))
                    .secondary()
                    .disabled(pending)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.sign_in_running = true;
                        this.start_manual(slug, provider, cx);
                    }))
                    .into_any_element(),
            );
        }
        buttons
    }

    pub(super) fn method_button(
        &self,
        slug: &'static str,
        provider: &'static str,
        method: SignIn,
        pending: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let (id, label) = match &method {
            SignIn::Default => (
                format!("connect-{slug}"),
                t!("login-sign-in", provider = provider),
            ),
            SignIn::Anonymous => (format!("connect-{slug}-guest"), t!("login-guest-use")),
            SignIn::Secret => (
                format!("connect-{slug}-cookies"),
                t!("login-sign-in", provider = provider),
            ),
            SignIn::Channel | SignIn::Path(_) => (
                format!("connect-{slug}-path"),
                t!("login-sign-in", provider = provider),
            ),
        };

        Button::new(SharedString::from(id))
            .label(label)
            .primary()
            .disabled(pending)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.sign_in_running = true;
                let method = method.clone();
                this.session
                    .update(cx, |session, cx| session.sign_in(slug, method, cx));
            }))
    }

    pub(super) fn account_modal(
        &self,
        accounts: AccountChoices,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        AccountPicker::new(accounts)
            .on_pick(cx.listener(|this, id: &SharedString, _, cx| {
                let id = id.to_string();
                this.session
                    .update(cx, |session, cx| session.submit_input(id, cx));
            }))
            .on_cancel(cx.listener(|this, _, _, cx| {
                this.session
                    .update(cx, |session, cx| session.cancel_sign_in(cx));
            }))
    }
}

/// How many buttons one sign-in method draws: the method itself, and the manual paste beside
/// a cookie one. A provider that draws exactly one never opens the choice dialog.
pub(super) fn method_count(method: &SignIn, web_sign_in: bool) -> usize {
    let manual = matches!(method, SignIn::Secret);
    usize::from(!manual || web_sign_in) + usize::from(manual)
}

/// The small pill that says Premium (filled with the accent) or Free (muted).
fn badge_pill(label: SharedString, premium: bool, theme: &ui::Theme) -> impl IntoElement {
    ui::spoken("settings-profile-badge", label)
        .flex_none()
        .px_2()
        .rounded_full()
        .text_size(theme.text(Text::Small))
        .map(|pill| match premium {
            true => pill.bg(theme.primary).text_color(theme.primary_foreground),
            false => pill.bg(theme.muted).text_color(theme.muted_foreground),
        })
}
