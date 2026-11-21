use std::path::PathBuf;
use std::time::Instant;

use crate::chrome::Chrome;
use crate::shared::device_code::device_code;
use crate::shared::popups::{AccountPicker, CookiePrompt};
use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Background, BoxShadow, ClipboardItem, Context, Entity, FontWeight, Hsla,
    IntoElement, Pixels, Render, SharedString, Task, Transformation, Window, div, img,
    linear_color_stop, linear_gradient, point, px, radians, relative, svg, transparent_black,
};
use i18n::t;
use music::{AccountChoices, SignIn, SignInPrompt};
use state::{Maple, ProviderInfo, Session, SessionState, Usage};
use ui::ActiveTheme as _;
use ui::{
    Avatar, Brand, Button, Checkbox, Initials, Input, LEADING, Modal, Room, Scrollbar, Scroller,
    Text,
};

/// How wide the wizard card stands.
const CARD: Pixels = px(400.);
/// The bare mark inside the badge, as the binary's asset source serves it. Replacing that one
/// file swaps in other art.
const BADGE_MARK: &str = "brand/maple-mark.svg";
/// The five-lobed leaf the backdrop and the badge scatter, an icon of the common pack.
const LEAF: &str = "icons/maple-leaf.svg";
/// The disc behind the mark, the mark inside it.
const BADGE: Pixels = px(250.);
const BADGE_MARK_SIZE: Pixels = px(160.);
/// The square the badge and its few small leaves share.
const BADGE_STAGE: Pixels = px(330.);
/// The gap between the card and the badge panel, and the panel's width.
const PANEL_GAP: Pixels = px(48.);
const PANEL: Pixels = px(300.);
/// The window width from which the badge panel shows beside the card.
const PANEL_FROM: Room = Room::Wide;
/// The brand name and the shadows of the card, the buttons and the badge.
const NAME_SIZE: Pixels = px(32.);
const CARD_SHADOW: (f32, f32) = (14., 40.);
const BADGE_SHADOW: (f32, f32) = (20., 50.);
const BUTTON_SHADOW: (f32, f32) = (6., 16.);
/// How strong the red glow under a brand button is.
const BUTTON_GLOW: f32 = 0.3;
/// The glows laid over the backdrop: where each centres (as parts of the window) and how far it
/// reaches. The palette gives their colours and strength. A glow is a stack of rings.
const GLOWS: [(f32, f32, f32); 2] = [(0.18, 0.2, 420.), (0.85, 0.85, 420.)];
const GLOW_RINGS: usize = 14;
/// How much stronger each ring paints than its share, so the stack still reads on cream.
const GLOW_BOOST: f32 = 0.6;
/// How far a disabled brand button fades.
const FADED: f32 = 0.55;
/// One drifting leaf, as the table below lists it.
type Drift = (f32, f32, f32, f32, f32, f32, f32, f32, f32);
/// The leaves drifting behind everything: where each starts (parts of the window), its size,
/// its tilt in degrees, its opacity, how fast it falls (windows per second), how far it sways
/// (windows) and how fast, and its phase.
const LEAVES: [Drift; 8] = [
    (0.06, 0.10, 52., -20., 0.22, 0.012, 0.012, 0.35, 0.0),
    (0.20, 0.74, 36., 40., 0.18, 0.010, 0.010, 0.30, 1.3),
    (0.46, 0.06, 24., 10., 0.16, 0.008, 0.008, 0.40, 2.1),
    (0.64, 0.84, 44., -35., 0.20, 0.013, 0.012, 0.28, 0.7),
    (0.88, 0.12, 56., 25., 0.22, 0.011, 0.014, 0.33, 3.4),
    (0.92, 0.60, 32., -10., 0.16, 0.009, 0.010, 0.37, 4.2),
    (0.03, 0.46, 24., 60., 0.14, 0.007, 0.008, 0.42, 5.0),
    (0.36, 0.90, 28., 15., 0.16, 0.010, 0.010, 0.31, 2.8),
];
/// How far a leaf may fall off the window before it wraps to the top, as parts of the height,
/// and how far it sways in tilt, in degrees.
const WRAP: f32 = 1.3;
const WRAP_START: f32 = 0.15;
const TILT_SWAY: f32 = 18.;
/// The leaves around the badge: where each sits in the stage, its size, tilt and opacity.
const BADGE_LEAVES: [(f32, f32, f32, f32, f32); 5] = [
    (0.02, 0.10, 28., -20., 0.5),
    (0.80, 0.04, 22., 30., 0.45),
    (0.92, 0.66, 30., -40., 0.5),
    (0.0, 0.72, 20., 20., 0.4),
    (0.66, 0.92, 18., 60., 0.35),
];
/// A provider's mark inside its button.
const MARK: Pixels = px(18.);
/// How hard the frosted card blurs the lattice behind it.
const FROST: Pixels = px(28.);
/// How tall the folder list stands before it scrolls, and how tall the bands are where it
/// fades out at its ends.
const FOLDERS: Pixels = px(168.);
const FADE: Pixels = px(16.);
/// How long and tall one step dot is.
const DOT_WIDTH: Pixels = px(22.);
const DOT_HEIGHT: Pixels = px(4.);
/// How wide a sign-in dialog stands, as on the settings page.
const DIALOG: Pixels = px(420.);
/// How wide the rule beside "or" is.
const RULE: Pixels = px(1.);
/// How many 120 Hz ticks pass between frames while the lattice drifts, which makes 30 Hz.
const DRIFT_TICKS: u32 = 4;
/// How many steps the wizard has, which the dots and the "Step N of 3" label count.
const STEPS: usize = 3;

/// Where the wizard is. It lives in the view rather than in `state` because it only matters
/// while the window is open: a launch with a saved session restores straight into the app, and
/// a first launch quit halfway simply starts over at the sign-in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    SignIn,
    Folders,
    Account,
}

impl Step {
    fn number(self) -> usize {
        match self {
            Self::SignIn => 1,
            Self::Folders => 2,
            Self::Account => 3,
        }
    }
}

pub struct LoginView {
    session: Entity<Session>,
    usage: Entity<Usage>,
    secret: Entity<Input>,
    manual_secret: Option<(&'static str, &'static str)>,
    step: Step,
    /// Whether the user started a sign-in here, so the session landing moves the wizard on. A
    /// session restored at launch lands without this and goes straight into the app.
    started_here: bool,
    started: Instant,
    pacing: Option<Task<()>>,
    scrollbar: Entity<Scrollbar>,
    /// The onboarding colours for the active theme's appearance, refreshed each render.
    brand: Brand,
}

impl LoginView {
    pub fn new(session: Entity<Session>, cx: &mut Context<Self>) -> Self {
        cx.observe(&session, |this, session, cx| {
            match session.read(cx).state() {
                SessionState::SignedIn(_) if this.started_here && this.step == Step::SignIn => {
                    this.started_here = false;
                    this.step = Step::Folders;
                    session.update(cx, |session, cx| session.check_premium(cx));
                }
                SessionState::SignedOut | SessionState::Failed(_) => {
                    this.started_here = false;
                    this.step = Step::SignIn;
                }
                _ => {}
            }
            cx.notify();
        })
        .detach();
        let usage = Maple::global(cx).usage.clone();
        cx.observe(&usage, |_, _, cx| cx.notify()).detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        Self {
            session,
            usage,
            secret: cx.new(|cx| Input::new("login-cookie-hint", cx)),
            manual_secret: None,
            step: Step::SignIn,
            started_here: false,
            started: Instant::now(),
            pacing: None,
            scrollbar: cx.new(|_| Scrollbar::inset()),
            brand: Brand::of(cx.theme()),
        }
    }

    /// Whether the wizard still has the window after a sign-in landed, so the root keeps this
    /// screen up over the app until the last step is done.
    pub fn stepping(&self) -> bool {
        self.step != Step::SignIn
    }

    fn acted(&self, cx: &mut Context<Self>) {
        self.usage.update(cx, |usage, cx| usage.report(cx));
    }

    fn consent(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = self.brand;
        let checked = self.usage.read(cx).consented();
        Checkbox::new("usage-consent", checked)
            .label(t!("login-usage-consent"))
            .max_w(CARD)
            .text_color(brand.detail)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.usage
                    .update(cx, |usage, cx| usage.consent(!checked, cx));
            }))
    }

    fn abandon(&mut self, cx: &mut Context<Self>) {
        self.acted(cx);
        self.clear_secret(cx);
        self.started_here = false;
        self.session
            .update(cx, |session, cx| session.cancel_sign_in(cx));
    }

    fn clear_secret(&mut self, cx: &mut Context<Self>) {
        self.manual_secret = None;
        self.secret.update(cx, |input, cx| input.set_text("", cx));
    }

    fn start(&mut self, slug: &'static str, method: SignIn, cx: &mut Context<Self>) {
        self.acted(cx);
        self.manual_secret = None;
        self.started_here = true;
        self.session
            .update(cx, |session, cx| session.sign_in(slug, method, cx));
    }

    fn start_manual(&mut self, slug: &'static str, provider: &'static str, cx: &mut Context<Self>) {
        self.acted(cx);
        self.manual_secret = Some((slug, provider));
        self.started_here = true;
        let hint = CookiePrompt::hint();
        self.secret.update(cx, |input, cx| input.set_hint(hint, cx));
        self.session
            .update(cx, |session, cx| session.sign_in_with_cookies(slug, cx));
    }

    fn submit_secret(&mut self, cx: &mut Context<Self>) {
        let text = self.secret.read(cx).text().to_string();
        if text.trim().is_empty() {
            return;
        }
        self.acted(cx);
        self.clear_secret(cx);
        self.session
            .update(cx, |session, cx| session.submit_input(text, cx));
    }

    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.step = step;
        cx.notify();
    }

    /// Ends the wizard: the root drops this screen and the app shows.
    fn finish(&mut self, cx: &mut Context<Self>) {
        self.step = Step::SignIn;
        cx.notify();
    }

    /// Signs the account out, which the session observer answers by returning to step 1.
    fn another_account(&mut self, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| session.sign_out(cx));
    }

    /// Eases the lattice's drift: asks for its next frame on the shared tick.
    fn pace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pacing.is_some() {
            return;
        }
        let timer = crate::shared::animation::next(DRIFT_TICKS, cx);
        let handle = window.window_handle();
        self.pacing = Some(cx.spawn(async move |this, cx| {
            timer.await;
            if this
                .update(cx, |this, cx| {
                    this.pacing = None;
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
            handle
                .update(cx, |_, window, _| window.on_next_frame(|_, _| {}))
                .ok();
        }));
    }

    /// The step dots and the "Step N of 3" label over every step.
    fn progress(&self, cx: &App) -> impl IntoElement {
        let brand = self.brand;
        let theme = cx.theme();
        let current = self.step.number();
        let label = t!("login-step-label", step = current, total = STEPS);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(div().flex().gap_1p5().children((1..=STEPS).map(|number| {
                div()
                    .w(DOT_WIDTH)
                    .h(DOT_HEIGHT)
                    .rounded_full()
                    .map(|dot| match number <= current {
                        true => dot.bg(brand_gradient(&brand)),
                        false => dot.bg(brand.dot_off),
                    })
            })))
            .child(
                ui::spoken("login-step-label", label)
                    .text_size(theme.text(Text::Label))
                    .text_color(brand.step_label),
            )
    }

    /// A step's title and the line under it.
    fn heading(&self, title: SharedString, detail: SharedString, cx: &App) -> impl IntoElement {
        let brand = self.brand;
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .id("login-title")
                    .role(Role::Heading)
                    .aria_level(1)
                    .aria_label(title.clone())
                    .text_center()
                    .text_size(theme.text(Text::Title))
                    .font_weight(FontWeight::BOLD)
                    .text_color(brand.title)
                    .child(title),
            )
            .child(
                div()
                    .id("login-status")
                    .role(Role::Status)
                    .aria_label(detail.clone())
                    .text_center()
                    .line_height(relative(LEADING))
                    .text_size(theme.text(Text::Body))
                    .text_color(brand.detail)
                    .child(detail),
            )
    }

    /// A rule with "or" in its middle, between the sign-in buttons and guest mode.
    fn divider(&self, cx: &App) -> impl IntoElement {
        let brand = self.brand;
        let theme = cx.theme();
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .child(div().flex_1().h(RULE).bg(brand.divider))
            .child(
                div()
                    .text_size(theme.text(Text::Tiny))
                    .text_color(brand.muted)
                    .child(t!("login-or")),
            )
            .child(div().flex_1().h(RULE).bg(brand.divider))
    }

    fn url_prompt(&self, url: String) -> impl IntoElement {
        let brand = self.brand;
        Button::new("copy-login-url")
            .icon("icons/copy.svg")
            .label(t!("menu-copy-link"))
            .outline()
            .small()
            .map(|button| outlined(button, &brand))
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            })
    }

    /// Step 1: the web sign-in as the main button, pasting cookies as a quiet one, then guest
    /// mode. While a browser sign-in waits, the buttons give way to a cancel.
    fn sign_in_step(
        &self,
        providers: &[ProviderInfo],
        pending: bool,
        waiting: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let brand = self.brand;
        let account = providers
            .iter()
            .find(|info| info.options.contains(&SignIn::Secret));
        let guest = providers
            .iter()
            .find(|info| info.options.contains(&SignIn::Anonymous))
            .map(|info| info.slug);

        let body = match (waiting, account) {
            (true, _) => div()
                .child(
                    Button::new("login-cancel")
                        .label(t!("common-cancel"))
                        .outline()
                        .map(|button| outlined(button, &brand))
                        .w_full()
                        .on_click(cx.listener(|this, _, _, cx| this.abandon(cx))),
                )
                .into_any_element(),
            (false, Some(info)) => {
                let (slug, name, web) = (info.slug, info.name, info.web_sign_in);
                let mark = img(icons::path("icons/youtubemusic-light.svg"))
                    .size(MARK)
                    .flex_none();
                let manual = Button::new("login-cookies-manual")
                    .label(t!("login-connect-cookies"))
                    .w_full()
                    .disabled(pending)
                    .on_click(cx.listener(move |this, _, _, cx| this.start_manual(slug, name, cx)));
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(web, |this| {
                        this.child(glowing(
                            Button::new("login-sign-in")
                                .label(t!("login-sign-in", provider = name))
                                .leading(mark)
                                .w_full()
                                .disabled(pending)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start(slug, SignIn::Secret, cx)
                                })),
                            pending,
                            &theme,
                            &brand,
                        ))
                    })
                    .child(match web {
                        true => manual
                            .ghost()
                            .map(|button| quiet(button, &brand))
                            .into_any_element(),
                        false => glowing(manual, pending, &theme, &brand).into_any_element(),
                    })
                    .into_any_element()
            }
            (false, None) => div().into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(body)
            .when_some(guest.filter(|_| !waiting), |this, slug| {
                this.child(self.divider(cx)).child(
                    Button::new("guest-mode")
                        .label(t!("login-guest-use"))
                        .icon("icons/hat-glasses.svg")
                        .outline()
                        .map(|button| outlined(button, &brand))
                        .w_full()
                        .disabled(pending)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.start(slug, SignIn::Anonymous, cx);
                        })),
                )
            })
            .into_any_element()
    }

    /// Step 2: the watched local folders, as Settings keeps them, with remove and add.
    fn folders_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let brand = self.brand;
        let theme = *cx.theme();
        let paths = self.session.read(cx).local_paths();
        let count = paths.len();
        let rows = paths.into_iter().enumerate().map(|(index, path)| {
            let removed = path.clone();
            div()
                .id(SharedString::from(format!("login-folder-{path}")))
                .role(Role::ListItem)
                .aria_label(path.clone())
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .flex()
                .items_center()
                .gap_2()
                .h(theme.metrics.control)
                .pl_3()
                .pr_1()
                .rounded(ui::corners(theme.radius))
                .border_1()
                .border_color(brand.outline)
                .bg(brand.row)
                .child(
                    svg()
                        .path(icons::path("icons/folder-open.svg"))
                        .size_4()
                        .flex_none()
                        .text_color(brand.link),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(brand.outline_text)
                        .child(path.clone()),
                )
                .child(
                    Button::new(SharedString::from(format!("login-remove-folder-{path}")))
                        .ghost()
                        .icon("icons/x.svg")
                        .small()
                        .flex_none()
                        .tooltip("settings-remove-folder")
                        .map(|button| quiet(button, &brand))
                        .tint(brand.detail)
                        .on_click(move |_, _, cx| {
                            let path = PathBuf::from(removed.clone());
                            Maple::global(cx)
                                .library
                                .clone()
                                .update(cx, |library, cx| library.remove_local_folder(path, cx));
                        }),
                )
                .into_any_element()
        });
        let list = match count {
            0 => ui::spoken("login-folders-none", t!("settings-local-folder-none"))
                .text_center()
                .text_color(brand.detail)
                .into_any_element(),
            _ => div()
                .id("login-folders")
                .role(Role::List)
                .aria_label(t!("settings-music-folders"))
                .flex()
                .flex_col()
                .max_h(FOLDERS)
                .min_h_0()
                .child(
                    Scroller::new("login-folders-scroll", &self.scrollbar)
                        .fade_ends(FADE)
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(rows),
                )
                .into_any_element(),
        };

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div().flex().flex_col().gap_2().child(list).child(
                    crate::shared::local::choose_button("login-add-folder")
                        .label(t!("settings-add-folder"))
                        .icon("icons/folder-plus.svg")
                        .outline()
                        .map(|button| outlined(button, &brand))
                        .w_full(),
                ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("login-skip")
                            .label(t!("login-skip"))
                            .ghost()
                            .map(|button| quiet(button, &brand))
                            .flex_1()
                            .on_click(cx.listener(|this, _, _, cx| this.go(Step::Account, cx))),
                    )
                    .child(
                        glowing(
                            Button::new("login-folders-continue")
                                .label(t!("login-continue"))
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| this.go(Step::Account, cx))),
                            false,
                            &theme,
                            &brand,
                        )
                        .flex_1(),
                    ),
            )
            .into_any_element()
    }

    /// Step 3: who is signed in, whether that account has Premium and what it unlocks, then
    /// the way into the app or back to step 1. A guest has no badge and no other account.
    fn account_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let brand = self.brand;
        let theme = *cx.theme();
        let session = self.session.read(cx);
        let guest = session.guest();
        let premium = session.premium().filter(|_| !guest);
        let provider = session.provider_name().unwrap_or_default();
        let SessionState::SignedIn(profile) = session.state().clone() else {
            return div().into_any_element();
        };
        let name: SharedString = match guest {
            true => t!("login-guest-title"),
            false => profile.display_name.clone().into(),
        };
        let avatar = match (&profile.avatar, guest) {
            (Some(avatar), false) => Avatar::new(Some(avatar.clone()))
                .size(theme.metrics.thumb)
                .into_any_element(),
            _ => Initials::new(name.clone(), theme.metrics.thumb).into_any_element(),
        };
        let badge = premium.map(|premium| {
            let (label, fill, ink): (_, Background, _) = match premium {
                true => (t!("login-premium"), brand_gradient(&brand), brand.on_accent),
                false => (t!("login-free"), brand.dot_off.into(), brand.detail),
            };
            ui::spoken("login-plan", label.clone())
                .flex_none()
                .px_2()
                .rounded_full()
                .bg(fill)
                .text_color(ink)
                .text_size(theme.text(Text::Tiny))
                .font_weight(FontWeight::SEMIBOLD)
                .child(label)
        });
        let perks = premium.is_some().then(|| {
            let perks = [
                t!("login-perk-quality"),
                t!("login-perk-ads"),
                t!("login-perk-downloads"),
            ];
            let count = perks.len();
            div()
                .id("login-perks")
                .role(Role::List)
                .aria_label(t!("login-perks"))
                .flex()
                .flex_col()
                .gap_1()
                .children(perks.into_iter().enumerate().map(|(index, perk)| {
                    div()
                        .id(("login-perk", index))
                        .role(Role::ListItem)
                        .aria_label(perk.clone())
                        .aria_position_in_set(index + 1)
                        .aria_size_of_set(count)
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_size(theme.text(Text::Small))
                        .text_color(brand.detail)
                        .child(
                            svg()
                                .path(icons::path("icons/check.svg"))
                                .size_4()
                                .flex_none()
                                .text_color(brand.red),
                        )
                        .child(perk)
                }))
        });

        div()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(ui::corners(theme.radius))
                    .border_1()
                    .border_color(brand.outline)
                    .bg(brand.row)
                    .text_color(brand.title)
                    .child(avatar)
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(ui::spoken("login-account-name", name).truncate())
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme.text(Text::Small))
                                    .text_color(brand.detail)
                                    .child(provider),
                            ),
                    )
                    .children(badge),
            )
            .children(perks)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(glowing(
                        Button::new("login-done")
                            .label(t!("login-continue"))
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| this.finish(cx))),
                        false,
                        &theme,
                        &brand,
                    ))
                    .when(!guest, |this| {
                        this.child(
                            Button::new("login-another-account")
                                .label(t!("login-use-another"))
                                .ghost()
                                .map(|button| quiet(button, &brand))
                                .w_full()
                                .on_click(cx.listener(|this, _, _, cx| this.another_account(cx))),
                        )
                    }),
            )
            .into_any_element()
    }

    /// The code a device sign-in is waiting on. Closing the dialog cancels the sign-in.
    fn code_prompt(&self, code: String, url: String, cx: &mut Context<Self>) -> impl IntoElement {
        Modal::new("login-code-prompt", t!("login-device-code", url = &url))
            .w(DIALOG)
            .close_button()
            .detail(t!("login-authorizing"))
            .child(device_code(code, cx))
            .action(
                Button::new("login-cancel-code")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.abandon(cx))),
            )
            .on_dismiss(cx.listener(|this, _, _, cx| this.abandon(cx)))
    }

    fn account_modal(&self, accounts: AccountChoices, cx: &mut Context<Self>) -> impl IntoElement {
        AccountPicker::new(accounts)
            .on_pick(cx.listener(|this, id: &SharedString, _, cx| {
                this.acted(cx);
                let id = id.to_string();
                this.session
                    .update(cx, |session, cx| session.submit_input(id, cx));
            }))
            .on_cancel(cx.listener(|this, _, _, cx| this.abandon(cx)))
    }

    fn secret_prompt(&self, provider: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        CookiePrompt::new(provider, self.secret.clone())
            .on_submit(cx.listener(|this, _, _, cx| this.submit_secret(cx)))
            .on_cancel(cx.listener(|this, _, _, cx| this.abandon(cx)))
    }
}

impl Render for LoginView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.session.read(cx).state().clone();
        let pending = self.session.read(cx).is_pending();
        let providers: Vec<ProviderInfo> = self.session.read(cx).providers().collect();
        let provider = providers
            .iter()
            .find(|info| info.options.contains(&SignIn::Secret))
            .map_or("", |info| info.name);
        let manual_secret = self.manual_secret.filter(|_| {
            matches!(
                &state,
                SessionState::Authorizing(Some(SignInPrompt::Secret))
            )
        });
        let waiting = match &state {
            SessionState::Authorizing(prompt) => {
                manual_secret.is_none() && !matches!(prompt, Some(SignInPrompt::Accounts(_)))
            }
            _ => false,
        };
        let prompt = match &state {
            SessionState::Authorizing(prompt) => prompt.clone(),
            _ => None,
        };
        let accounts = match &prompt {
            Some(SignInPrompt::Accounts(accounts)) => Some(accounts.clone()),
            _ => None,
        };
        let code = match &prompt {
            Some(SignInPrompt::Code { code, url }) => Some((code.clone(), url.clone())),
            _ => None,
        };
        let url = match prompt {
            Some(SignInPrompt::Url(url)) => Some(url),
            _ => None,
        };
        let failure = providers.iter().find_map(|info| info.error.clone());

        let (title, detail) = match self.step {
            Step::SignIn => (
                t!("login-step-sign-in-title", provider = provider),
                match &state {
                    SessionState::Restoring => t!("login-restoring"),
                    _ if waiting => t!("login-authorizing"),
                    _ => t!("login-step-sign-in-detail"),
                },
            ),
            Step::Folders => (
                t!("login-step-folders-title"),
                t!("login-step-folders-detail", provider = provider),
            ),
            Step::Account => (t!("login-step-done-title"), t!("login-step-done-detail")),
        };

        let theme = *cx.theme();
        self.brand = Brand::of(&theme);
        let brand = self.brand;
        let asking = self.usage.read(cx).asking() && self.step == Step::SignIn;
        let animates = ui::motion::animates(cx);
        if animates {
            self.pace(window, cx);
        }
        let time = match animates {
            true => self.started.elapsed().as_secs_f32(),
            false => 0.,
        };
        let beside = Chrome::window_room(window).fits(PANEL_FROM);

        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(Maple::global(cx).settings.read(cx), cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<Pixels> = None;

        let body = match self.step {
            Step::SignIn => self.sign_in_step(&providers, pending, waiting, cx),
            Step::Folders => self.folders_step(cx),
            Step::Account => self.account_step(cx),
        };

        let card = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap_5()
            .w(CARD)
            .max_w_full()
            .min_h_0()
            .max_h_full()
            .p_8()
            .rounded(ui::corners(theme.radius))
            .border_1()
            .border_color(brand.card_border)
            .bg(brand.card)
            .backdrop_blur(FROST)
            .shadow(vec![shadow(brand.card_shadow, CARD_SHADOW)])
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .items_center()
                    .gap_3()
                    .child(self.progress(cx))
                    .child(self.heading(title, detail, cx))
                    .when_some(
                        failure.filter(|_| self.step == Step::SignIn),
                        |this, failure| this.child(crate::shared::trouble::trouble(failure, true)),
                    )
                    .when_some(url, |this, url| this.child(self.url_prompt(url))),
            )
            .child(div().flex_none().child(body));

        div()
            .id("login")
            .relative()
            .size_full()
            .overflow_hidden()
            .text_color(brand.title)
            .bg(linear_gradient(
                180.,
                linear_color_stop(brand.cream_top, 0.),
                linear_color_stop(brand.cream_bottom, 1.),
            ))
            .when_some(radius, |this, radius| this.rounded(radius))
            .children(
                GLOWS
                    .into_iter()
                    .zip(brand.glow)
                    .map(|(at, color)| peach_glow(at, color)),
            )
            .child(drifting_leaves(time, &brand))
            // The card never runs past the window: it shrinks to fit, and its folder list scrolls.
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .size_full()
                    .p(theme.metrics.pad)
                    .pt(theme.metrics.title_bar)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(PANEL_GAP)
                            .max_w_full()
                            .min_h_0()
                            .max_h_full()
                            .child(card)
                            .when(beside, |this| this.child(self.panel())),
                    )
                    .when(asking, |this| {
                        this.child(div().flex_none().child(self.consent(cx)))
                    }),
            )
            .when_some(manual_secret, |this, (_, provider)| {
                this.child(self.secret_prompt(provider, cx).into_any_element())
            })
            .when_some(accounts, |this, accounts| {
                this.child(self.account_modal(accounts, cx).into_any_element())
            })
            .when_some(code, |this, (code, url)| {
                this.child(self.code_prompt(code, url, cx).into_any_element())
            })
    }
}

/// The brand gradient, coral into maple red from left to right, for the primary buttons, the
/// active step dot and the Premium badge.
fn brand_gradient(brand: &Brand) -> Background {
    linear_gradient(
        90.,
        linear_color_stop(brand.coral, 0.),
        linear_color_stop(brand.red, 1.),
    )
}

/// A shadow of `color` that falls `(drop, blur)` below its element.
fn shadow(color: Hsla, (drop, blur): (f32, f32)) -> BoxShadow {
    BoxShadow {
        color,
        offset: point(px(0.), px(drop)),
        blur_radius: px(blur),
        spread_radius: px(0.),
        inset: false,
    }
}

/// Dresses a button as the wizard's main one: white text on the brand gradient with a soft red
/// glow under it. The gradient is the wrapper's, since a button fills with one colour, so the
/// button inside goes without a fill. A wrapper that is disabled fades.
fn glowing(button: Button, disabled: bool, theme: &ui::Theme, brand: &Brand) -> gpui::Div {
    div()
        .w_full()
        .rounded(ui::corners(theme.radius))
        .bg(brand_gradient(brand))
        .shadow(vec![shadow(brand.red.opacity(BUTTON_GLOW), BUTTON_SHADOW)])
        .when(disabled, |this| this.opacity(FADED))
        .child(button.backgroundless().tint(brand.on_accent))
}

/// Gives an outline button the wizard's cream look: a warm border, a translucent white fill
/// and plum text.
fn outlined(button: Button, brand: &Brand) -> Button {
    button
        .fill(brand.row, brand.row_hover)
        .tint(brand.outline_text)
        .border_color(brand.outline)
}

/// Gives a ghost button the wizard's quiet link look: reddish text and a faint warm hover.
fn quiet(button: Button, brand: &Brand) -> Button {
    button
        .fill(transparent_black(), brand.outline.opacity(0.4))
        .tint(brand.link)
}

/// One of the peach glows over the cream, drawn as stacked discs that each add a little of the
/// colour, since a fill cannot fade radially.
fn peach_glow((x, y, reach): (f32, f32, f32), color: Hsla) -> impl IntoElement {
    div()
        .absolute()
        .left(relative(x))
        .top(relative(y))
        .children((0..GLOW_RINGS).map(move |ring| {
            let across = reach * (1. - ring as f32 / GLOW_RINGS as f32);
            div()
                .absolute()
                .left(px(-across))
                .top(px(-across))
                .size(px(across * 2.))
                .rounded_full()
                .bg(color.opacity(color.a / GLOW_RINGS as f32 * GLOW_BOOST))
        }))
}

/// A leaf of the common pack in coral at `opacity`, tilted by `tilt` degrees.
fn leaf(size: f32, tilt: f32, opacity: f32, brand: &Brand) -> gpui::Svg {
    svg()
        .path(icons::path(LEAF))
        .size(px(size))
        .flex_none()
        .text_color(brand.coral.opacity(opacity))
        .with_transformation(Transformation::rotate(radians(tilt.to_radians())))
}

/// The leaves behind the card, `time` seconds into their fall: each drifts down with a gentle
/// sway and tilt and wraps to the top. At time zero, which is what reduced motion gets, they
/// stand where they started.
fn drifting_leaves(time: f32, brand: &Brand) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .children(
            LEAVES.map(|(x, y, size, tilt, opacity, fall, sway, rate, phase)| {
                let wave = (time * rate * std::f32::consts::TAU + phase).sin();
                let down = (y + WRAP_START + time * fall).rem_euclid(WRAP) - WRAP_START;
                div()
                    .absolute()
                    .left(relative(x + wave * sway))
                    .top(relative(down))
                    .child(leaf(size, tilt + wave * TILT_SWAY, opacity, brand))
            }),
        )
}

impl LoginView {
    /// The panel beside the card: the round badge holding the bare mark among a few small
    /// leaves, then the name and the tagline.
    fn panel(&self) -> impl IntoElement {
        let brand = self.brand;
        let stage = f32::from(BADGE_STAGE);
        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap_3()
            .w(PANEL)
            .child(
                div()
                    .relative()
                    .size(BADGE_STAGE)
                    .flex_none()
                    .children(BADGE_LEAVES.map(|(x, y, size, tilt, opacity)| {
                        div()
                            .absolute()
                            .left(px(x * stage))
                            .top(px(y * stage))
                            .child(leaf(size, tilt, opacity, &brand))
                    }))
                    .child(
                        div()
                            .absolute()
                            .top((BADGE_STAGE - BADGE) / 2.)
                            .left((BADGE_STAGE - BADGE) / 2.)
                            .size(BADGE)
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .border_8()
                            .border_color(brand.badge_ring)
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(brand.badge_light, 0.),
                                linear_color_stop(brand.badge_shade, 1.),
                            ))
                            .shadow(vec![shadow(brand.badge_shadow, BADGE_SHADOW)])
                            .child(img(BADGE_MARK).size(BADGE_MARK_SIZE)),
                    ),
            )
            .child(
                div()
                    .text_size(NAME_SIZE)
                    .font_weight(FontWeight::EXTRA_BOLD)
                    .text_color(brand.title)
                    .child(t!("common-maple")),
            )
            .child(
                div()
                    .text_center()
                    .text_color(brand.detail)
                    .child(t!("login-tagline")),
            )
    }
}
