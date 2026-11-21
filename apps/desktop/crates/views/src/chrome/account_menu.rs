//! The title bar's account menu: who is signed in, the pages tied to them, switching account,
//! the quick settings (player style and theme) and the ways out.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Div, Entity, FontWeight, Pixels, SharedString, div, px};
use i18n::t;
use music::StoredAccount;
use router::{Destination, SettingsPage, navigate, open_settings};
use state::{Maple, PlayerStyle, SessionState, ThemeFamily};
use ui::{
    ActiveTheme as _, Avatar, Button, Initials, Look, Menu, MenuItem, Picker, Popovers, Scrollbar,
    Separator, SubmenuState, Text, Theme, ThemeKind, ThemeOverrides,
};

use crate::shared::confirm::{Confirm, Kind};

/// Where community themes are browsed.
const COMMUNITY_THEMES: &str = "https://v2.youtube-music.app/themes";
/// Where problems and ideas are reported.
const ISSUES: &str = "https://github.com/Venipa/maple/issues";
/// The smallest profile picture in the menu's header; it grows to  times the font size.
const AVATAR_MIN: Pixels = px(36.);
const AVATAR_SCALE: f32 = 3.;
/// The profile picture in a stored account's row.
const ROW_AVATAR: Pixels = px(20.);
/// The side of a theme's colour swatch.
/// How many lines a long account name wraps onto before it is cut.
const NAME_LINES: usize = 2;
const SWATCH: Pixels = px(14.);
/// The menu is this many font sizes wide, kept between the two bounds; a submenu likewise.
const MENU_EM: f32 = 21.5;
const MENU_MIN: Pixels = px(260.);
const MENU_MAX: Pixels = px(400.);
const SUBMENU_EM: f32 = 17.8;
const SUBMENU_MIN: Pixels = px(250.);
const SUBMENU_MAX: Pixels = px(360.);
/// How tall a submenu grows before it scrolls.
const SUBMENU_HEIGHT: Pixels = px(340.);

/// What the account menu keeps between frames: the state and scrollbar of each submenu and of
/// the menu itself.
pub(crate) struct AccountMenu {
    accounts: SubmenuState,
    accounts_bar: Entity<Scrollbar>,
    themes: SubmenuState,
    themes_bar: Entity<Scrollbar>,
    bar: Entity<Scrollbar>,
}

impl AccountMenu {
    pub(crate) fn new<T: 'static>(cx: &mut Context<T>) -> Self {
        let view = cx.entity_id();
        Self {
            accounts: SubmenuState::default(),
            accounts_bar: cx.new(|_| Scrollbar::inset().watching(view)),
            themes: SubmenuState::default(),
            themes_bar: cx.new(|_| Scrollbar::inset().watching(view)),
            bar: cx.new(|_| Scrollbar::inset().watching(view)),
        }
    }

    /// The account button with its menu, built for the session and settings as they are now.
    pub(crate) fn picker(&self, popovers: &Popovers, cx: &mut App) -> Picker {
        let theme = *cx.theme();
        let maple = Maple::global(cx);
        let session = maple.session.read(cx);
        let settings = maple.settings.read(cx);
        let signed_in = session.authenticated();
        let (name, avatar) = match session.state() {
            SessionState::SignedIn(profile) if signed_in => (
                SharedString::from(profile.display_name.clone()),
                profile.avatar.clone(),
            ),
            _ => (t!("login-guest-title"), None),
        };
        let badge = session.premium().filter(|_| signed_in);
        let slug = session
            .providers()
            .find(|info| info.active)
            .or_else(|| session.providers().next())
            .map(|info| info.slug)
            .unwrap_or_default();
        let accounts: Vec<StoredAccount> = session.accounts(slug);
        let quiet = settings.player_style() == PlayerStyle::Quiet;
        let adaptive = settings.adaptive_theme();
        let families = settings.theme_families().to_vec();
        let chosen_family = settings
            .theme_variant()
            .map(|(family, _)| family.id.clone());
        let chosen_kind = settings.theme().to_owned();
        let current = match settings.theme_variant() {
            Some((family, variant)) if family.variants.len() > 1 => {
                SharedString::from(format!("{} {}", family.name, variant.name))
            }
            Some((family, _)) => SharedString::from(family.name.clone()),
            None => ThemeKind::from_id(settings.theme()).label(),
        };

        let avatar_size = AVATAR_MIN.max(theme.font_size * AVATAR_SCALE);
        let menu_width = (theme.font_size * MENU_EM).max(MENU_MIN).min(MENU_MAX);
        let submenu_width = (theme.font_size * SUBMENU_EM)
            .max(SUBMENU_MIN)
            .min(SUBMENU_MAX);
        let popover = popovers.clone();
        let header = div().flex().flex_col().gap_2().p_2().child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(picture(avatar.as_deref(), &name, avatar_size))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .overflow_hidden()
                                .line_clamp(NAME_LINES)
                                .text_ellipsis()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(name.clone()),
                        )
                        .children(badge.map(|premium| pill(premium, &theme))),
                )
                .when(!signed_in, |this| {
                    let popover = popover.clone();
                    this.child(
                        Button::new("account-menu-sign-in")
                            .label(t!("settings-sign-in"))
                            .small()
                            .primary()
                            .on_click(move |_, _, cx| {
                                popover.close();
                                navigate(Destination::Settings(SettingsPage::Account), cx)
                            }),
                    )
                }),
        );

        let switch = signed_in.then(|| {
            let subtitle = accounts
                .iter()
                .find(|account| account.active)
                .map_or_else(|| name.to_string(), |account| account.name.clone());
            let rows = accounts.iter().map(|account| {
                let id = account.id.clone();
                let popover = popover.clone();
                let item = MenuItem::new(
                    SharedString::from(format!("account-stored-{id}")),
                    account.name.clone(),
                )
                .leading(picture(
                    account.avatar.as_deref(),
                    &account.name,
                    ROW_AVATAR,
                ))
                .selected(account.active)
                .on_click(move |_, _, cx| {
                    popover.close();
                    Maple::global(cx)
                        .session
                        .clone()
                        .update(cx, |session, cx| session.switch_account(slug, &id, cx));
                });
                match account.premium {
                    Some(premium) => item.trailing(pill(premium, &theme)),
                    None => item,
                }
            });
            let add = popover.clone();
            let menu = Menu::new("account-switch-menu")
                .w(submenu_width)
                .max_h(SUBMENU_HEIGHT)
                .scrollbar(self.accounts_bar.clone())
                .items(rows)
                .item(MenuItem::separator("account-switch-rule"))
                .item(
                    MenuItem::new("account-add", t!("settings-add-account"))
                        .icon("icons/plus.svg")
                        .on_click(move |_, _, cx| {
                            // the sign-in prompts live on the Account page
                            add.close();
                            navigate(Destination::Settings(SettingsPage::Account), cx)
                        }),
                );
            MenuItem::new("account-switch", t!("account-switch"))
                .icon("icons/arrow-right-left.svg")
                .detail(muted(subtitle, &theme))
                .submenu(menu, self.accounts.clone())
        });

        let mut rows: Vec<MenuItem> = vec![heading("account-theme-builtin", &theme)];
        for kind in ThemeKind::ALL {
            let palette = Theme::for_kind(kind.resolved(cx));
            rows.push(
                MenuItem::new(
                    SharedString::from(format!("account-theme-kind-{}", kind.id())),
                    kind.label(),
                )
                .leading(swatch(&palette))
                .selected(chosen_kind == kind.id())
                .on_click(move |_, _, cx| apply_kind(kind, cx)),
            );
        }
        let (bundled, installed): (Vec<_>, Vec<_>) =
            families.into_iter().partition(|family| family.bundled);
        for (key, list) in [
            ("account-theme-bundled", bundled),
            ("account-theme-installed", installed),
        ] {
            if list.is_empty() {
                continue;
            }
            rows.push(heading(key, &theme));
            rows.extend(list.iter().map(|family| {
                family_row(family, chosen_family.as_ref() == Some(&family.id), adaptive)
            }));
        }
        let browse = popover.clone();
        let footer = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(Separator::horizontal().mx_2())
            .child(
                Button::new("account-theme-browse")
                    .ghost()
                    .small()
                    .w_full()
                    .label(t!("account-theme-browse"))
                    .trailing("icons/external-link.svg")
                    .on_click(move |_, _, cx| {
                        browse.close();
                        cx.open_url(COMMUNITY_THEMES)
                    }),
            );
        let themes = Menu::new("account-theme-menu")
            .w(submenu_width)
            .max_h(SUBMENU_HEIGHT)
            .scrollbar(self.themes_bar.clone())
            .items(rows)
            .footer(footer);

        let (about, help, sign_out) = (popover.clone(), popover.clone(), popover.clone());
        let (manage, history, settings_row) = (popover.clone(), popover.clone(), popover);
        let leave = move |open: fn(&mut App), popover: Popovers| {
            move |_: &gpui::ClickEvent, _: &mut gpui::Window, cx: &mut App| {
                popover.close();
                open(cx)
            }
        };
        let footer = signed_in.then(|| {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(Separator::horizontal().mx_2())
                .child(
                    Button::new("account-sign-out")
                        .ghost()
                        .small()
                        .w_full()
                        .icon("icons/log-out.svg")
                        .label(t!("settings-sign-out"))
                        .on_click(move |_, _, cx| {
                            sign_out.close();
                            Confirm::ask(Kind::SignOut, sign_out_now, cx)
                        }),
                )
        });
        let menu = Menu::new("account-menu")
            .w(menu_width)
            .scrollbar(self.bar.clone())
            .header(header)
            .item(MenuItem::separator("account-menu-head"))
            .item(
                MenuItem::new("account-manage-row", t!("tool-account"))
                    .icon("icons/user-round.svg")
                    .on_click(leave(
                        |cx| navigate(Destination::Settings(SettingsPage::Account), cx),
                        manage,
                    )),
            )
            .item(
                MenuItem::new("account-history-row", t!("nav-history"))
                    .icon("icons/rotate-ccw-clock.svg")
                    .on_click(leave(|cx| navigate(Destination::History, cx), history)),
            )
            .item(
                MenuItem::new("account-settings-row", t!("nav-settings"))
                    .icon("icons/settings.svg")
                    .on_click(leave(open_settings, settings_row)),
            )
            .items(switch)
            .item(heading("account-quick", &theme))
            .item(
                MenuItem::new("account-quiet", t!("player-quiet"))
                    .icon("icons/moon.svg")
                    .checked(quiet)
                    .stays_open()
                    .on_click(move |_, _, cx| {
                        let style = match quiet {
                            true => PlayerStyle::YouTubeMusic,
                            false => PlayerStyle::Quiet,
                        };
                        Maple::global(cx)
                            .settings
                            .clone()
                            .update(cx, |settings, cx| settings.set_player_style(style, cx));
                    }),
            )
            .item(
                MenuItem::new("account-theme", t!("account-theme"))
                    .icon("icons/palette.svg")
                    .detail(muted(current, &theme))
                    .submenu(themes, self.themes.clone()),
            )
            .item(MenuItem::separator("account-menu-quick"))
            .item(
                MenuItem::new("account-about", t!("settings-page-about-maple"))
                    .icon("icons/info.svg")
                    .on_click(move |_, _, cx| {
                        about.close();
                        navigate(Destination::Settings(SettingsPage::About), cx)
                    }),
            )
            .item(
                MenuItem::new("account-help", t!("account-help"))
                    .icon("icons/external-link.svg")
                    .on_click(move |_, _, cx| {
                        help.close();
                        cx.open_url(ISSUES)
                    }),
            )
            .when_some(footer, |menu, footer| menu.footer(footer));

        Picker::icon("account", popovers, "icons/circle-user-round.svg")
            .avatar(avatar.map(SharedString::from))
            .tooltip("tool-account")
            .menu(menu)
    }
}

/// A profile picture, or the initials of `name` when there is none.
fn picture(url: Option<&str>, name: &str, size: Pixels) -> AnyElement {
    match url {
        Some(url) => Avatar::new(Some(url.to_owned()))
            .size(size)
            .into_any_element(),
        None => Initials::new(name.to_owned(), size).into_any_element(),
    }
}

/// The small pill that says Premium (filled with the accent) or Free (muted).
fn pill(premium: bool, theme: &Theme) -> impl IntoElement {
    let (label, fill, text) = match premium {
        true => (
            t!("settings-profile-premium"),
            theme.primary,
            theme.primary_foreground,
        ),
        false => (
            t!("settings-profile-free"),
            theme.muted,
            theme.muted_foreground,
        ),
    };
    div()
        .flex_none()
        .px_2()
        .rounded_full()
        .text_size(theme.text(Text::Small))
        .bg(fill)
        .text_color(text)
        .child(label)
}

/// Muted small text, for a subtitle.
fn muted(text: impl Into<SharedString>, theme: &Theme) -> Div {
    div()
        .truncate()
        .text_size(theme.text(Text::Small))
        .text_color(theme.muted_foreground)
        .child(text.into())
}

/// A group heading in a menu: a row with no action, named by the Fluent `key`.
fn heading(key: &'static str, theme: &Theme) -> MenuItem {
    let label = i18n::lookup(key, None);
    MenuItem::new(key, label.clone()).content(muted(label, theme).px_2().py_1())
}

/// A colour swatch of a theme: its background with its accent inside.
fn swatch(palette: &Theme) -> impl IntoElement {
    div()
        .size(SWATCH)
        .rounded_full()
        .border_1()
        .border_color(palette.border)
        .bg(palette.background)
        .flex()
        .items_center()
        .justify_center()
        .child(div().size(SWATCH / 2.).rounded_full().bg(palette.primary))
}

/// The row of a theme family, checked while it is the chosen one and disabled under the adaptive
/// theme, which tints only the neutral themes.
fn family_row(family: &ThemeFamily, chosen: bool, adaptive: bool) -> MenuItem {
    let palette = family
        .variants
        .first()
        .map_or_else(Theme::dark, |variant| variant.palette());
    let id = family.id.clone();
    MenuItem::new(
        SharedString::from(format!("account-theme-family-{}", family.id)),
        family.name.clone(),
    )
    .leading(swatch(&palette))
    .selected(chosen)
    .when(adaptive, MenuItem::disabled)
    .on_click(move |_, _, cx| {
        let settings = Maple::global(cx).settings.clone();
        let overrides = settings.update(cx, |settings, cx| {
            settings.set_theme_family(&id, cx);
            settings.theme_overrides()
        });
        fade(ThemeKind::Dark, &overrides, cx);
    })
}

/// Picks a built-in theme and fades the window to it.
fn apply_kind(kind: ThemeKind, cx: &mut App) {
    let settings = Maple::global(cx).settings.clone();
    let overrides = settings.update(cx, |settings, cx| {
        settings.set_theme(kind.id(), cx);
        settings.theme_overrides()
    });
    fade(kind, &overrides, cx);
}

/// Fades the window to `kind` under the user's other looks and the cover tint now showing.
fn fade(kind: ThemeKind, overrides: &ThemeOverrides, cx: &mut App) {
    let (tint, tint_secondary) = (cx.theme().tint, cx.theme().tint_secondary);
    let look = Look {
        kind,
        tint,
        tint_secondary,
        ..Maple::global(cx).settings.read(cx).look()
    };
    Theme::fade(look, overrides, cx);
}

/// Signs the active account out, once the confirmation is answered.
fn sign_out_now(cx: &mut App) {
    Maple::global(cx).session.clone().update(cx, |session, cx| {
        let active = session.providers().find(|info| info.active);
        if let Some(info) = active {
            session.forget(info.slug, cx);
        }
    });
}
