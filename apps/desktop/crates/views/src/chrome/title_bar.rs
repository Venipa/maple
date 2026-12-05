#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use gpui::Decorations;
use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{Animation, AnimationExt as _, AnyElement, App, ElementId, Window, div, px};
use gpui::{
    AnyView, Context, Entity, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render,
};
use ui::TrafficLightControls;
use ui::WindowControls;
use ui::{ActiveTheme as _, Button, Motion, Popovers, Spinner, Text, ease_out_cubic};

use crate::chrome::account_menu::AccountMenu;
use crate::chrome::downloads::DownloadsButton;
use crate::chrome::{Expanded, SidebarRight};
use crate::shared::powerbar::Powerbar;
use i18n::t;
use input::{Refresh, TogglePowerbar};
use router::{Destination, Navigation};
use state::{AppSettings, Maple};

const SYSTEM_ZOOMS: bool = cfg!(target_os = "windows");
/// The rule between the current screen's controls and the account and sidebar segment.
const SEGMENT_RULE: Pixels = px(1.);
/// The least room either half of the bar's middle keeps beside the search field, so centring
/// the field never squeezes the history buttons or the page controls.
const MIN_SIDE: Pixels = px(120.);
/// The widest the player's "Playing from" label draws before it truncates, so the tabs and the
/// window controls keep their room.
const FROM_MAX: Pixels = px(220.);
/// The same label's width in a window narrower than `Room::Roomy`.
const FROM_MAX_NARROW: Pixels = px(96.);
/// How far below their place a mode's controls start as they fade in.
const LIFT: Pixels = px(4.);

/// Tells whether the page a refresh reloaded is still waiting for its data.
pub(crate) type Busy = Box<dyn Fn(&App) -> bool>;

/// The height of AppKit's traffic-light buttons, which the bar centres them by.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS_SIZE: f32 = 14.;
/// The extra room round corners leave before the traffic lights, since their wider curve
/// otherwise crowds the close button.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS_ROUND_PAD: f32 = 4.;
/// The bar's bottom border, which sits inside its height and so out of the centring.
#[cfg(target_os = "macos")]
const TITLE_BAR_BORDER: f32 = 1.;
/// Where hidden traffic lights go: past the window's left edge, where nothing draws or hits them.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS_HIDDEN: f32 = -200.;
/// The width of the three traffic lights and the gap the title bar leaves after them.
#[cfg(target_os = "macos")]
const TRAFFIC_LIGHTS_SPAN: f32 = 65.;

#[derive(Clone, PartialEq)]
pub(crate) struct TitleBarOptions {
    pub navigation: bool,
    pub sidebar_open: bool,
    /// The width the left sidebar occupies, which the history buttons right-align within.
    pub sidebar_width: Pixels,
    /// Whether the full sidebar stands beside the content, so the bar's left segment continues
    /// it to the top and the sidebar toggle has nothing to do.
    pub sidebar_column: bool,
    pub sidebar_right: Option<bool>,
    pub border: bool,
    pub content: Option<AnyView>,
    /// Lets the fullscreen ambient background show through behind the controls.
    pub transparent: bool,
}

impl Default for TitleBarOptions {
    fn default() -> Self {
        Self {
            navigation: false,
            sidebar_open: false,
            sidebar_width: Pixels::ZERO,
            sidebar_column: false,
            sidebar_right: None,
            border: true,
            content: None,
            transparent: false,
        }
    }
}

/// What the bar is for. Each mode holds only the controls that work there: browsing has the
/// history, search and account; the expanded player its close button, tabs and fold; settings
/// a Done and their own search.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Player,
    Settings,
}

pub(crate) enum TitleBarEvent {
    ToggleSidebar,
    ToggleSidebarRight,
}

pub(crate) struct TitleBar {
    navigation: Entity<Navigation>,
    settings: Entity<AppSettings>,
    options: TitleBarOptions,
    grabbed: bool,
    /// Set by a refresh and dropped once the page has its data or the user moves on, so the
    /// refresh button turns for exactly that long.
    busy: Option<Busy>,
    /// The refresh icon's turn, which springs back to rest once `busy` is gone.
    downloads: Entity<DownloadsButton>,
    /// The account menu's group, so it closes when another of the bar's menus opens.
    popovers: Popovers,
    /// The account menu's submenus and scrollbars.
    account_menu: AccountMenu,
    /// How far the middle of the bar is narrowed from its left (positive) or right (negative)
    /// edge so the search field lands on the window's centre, whatever the controls on either
    /// side take. Measured from the field's own place, so it settles in a frame or two.
    centring: Pixels,
}

impl EventEmitter<TitleBarEvent> for TitleBar {}

impl TitleBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let navigation = router::trail(cx);
        let settings = Maple::global(cx).settings.clone();

        cx.observe(&navigation, |this, _, cx| {
            this.busy = None;
            cx.notify();
        })
        .detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<crate::chrome::Expanded>(|_, cx| cx.notify())
            .detach();
        cx.observe(&Maple::global(cx).session.clone(), |_, _, cx| cx.notify())
            .detach();
        // The "Playing from" label follows the queue, not the playback clock, which ticks.
        cx.observe(&Maple::global(cx).queue.clone(), |_, _, cx| cx.notify())
            .detach();
        Self {
            navigation,
            settings,
            options: TitleBarOptions::default(),
            grabbed: false,
            busy: None,
            downloads: cx.new(DownloadsButton::new),
            popovers: Popovers::default(),
            account_menu: AccountMenu::new(cx),
            centring: Pixels::ZERO,
        }
    }

    /// Takes the edges of the free gap the search field sits in, from the history buttons to the
    /// page controls, and moves the bar's middle so the field's centre lands on the window's. A
    /// gap too narrow to give up that much keeps the field in its middle instead, narrowed if it
    /// must, so nothing is pushed over the controls. The room is reckoned with the field's full
    /// width rather than the width it drew at, so a field that narrows never moves the answer.
    fn centre(&mut self, left: Pixels, right: Pixels, window: &Window, cx: &mut Context<Self>) {
        // The middle is drawn shifted by the current centring, so undo it to get its natural
        // edges, then solve in one step: a left margin `m` (or right margin `-m`) centres the
        // field, which sits in the middle of the shifted span, when `m = W - L - R`. Solving it
        // directly instead of nudging toward it keeps the field still: a nudge changes the span
        // it is measured against, so it never settled.
        let left = left - self.centring.max(Pixels::ZERO);
        let right = right + (-self.centring).max(Pixels::ZERO);
        let field = crate::shared::powerbar::field_width(window);
        let room = (right - left - field - MIN_SIDE * 2.).max(Pixels::ZERO);
        let next = (window.viewport_size().width - left - right).clamp(-room, room);
        if (next - self.centring).abs() > px(0.5) {
            self.centring = next;
            cx.notify();
        }
    }

    /// Turns the refresh button until `busy` says the reloaded page has its data.
    pub fn refreshing(&mut self, busy: Busy, cx: &mut Context<Self>) {
        self.busy = Some(busy);
        cx.notify();
    }

    pub fn set_options(&mut self, options: TitleBarOptions, cx: &mut Context<Self>) {
        if self.options == options {
            return;
        }
        self.options = options;
        cx.notify();
    }

    fn history(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.busy.as_ref().is_some_and(|busy| !busy(cx)) {
            self.busy = None;
        }
        let refreshing = self.busy.is_some();
        let hover = cx.theme().sidebar_accent;
        let navigation = self.navigation.read(cx);
        let (can_back, can_forward) = (navigation.can_go_back(), navigation.can_go_forward());
        let refreshes = navigation.current().refreshes();
        let back = self.navigation.clone();
        let forward = self.navigation.clone();

        div()
            .id("titlebar-history")
            .role(Role::Toolbar)
            .aria_label(i18n::lookup("nav-trail", None))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("history-back")
                    .ghost()
                    .icon("icons/chevron-left.svg")
                    .tooltip("nav-back")
                    .disabled(!can_back)
                    .size_8()
                    .px_0()
                    .when(can_back, |button| {
                        button
                            .hover(move |style| style.bg(hover))
                            .active(move |style| style.bg(hover))
                    })
                    .on_click(move |_, _, cx| {
                        back.update(cx, |navigation, cx| navigation.back(cx))
                    }),
            )
            .child(
                Button::new("history-forward")
                    .ghost()
                    .icon("icons/chevron-right.svg")
                    .tooltip("nav-forward")
                    .disabled(!can_forward)
                    .size_8()
                    .px_0()
                    .when(can_forward, |button| {
                        button
                            .hover(move |style| style.bg(hover))
                            .active(move |style| style.bg(hover))
                    })
                    .on_click(move |_, _, cx| {
                        forward.update(cx, |navigation, cx| navigation.forward(cx))
                    }),
            )
            .when(refreshes, |history| {
                history.child(
                    Button::new("history-refresh")
                        .ghost()
                        .map(|button| match refreshing {
                            true => button.leading(Spinner::new("history-refreshing")),
                            false => button.icon("icons/refresh-cw.svg"),
                        })
                        .tooltip("app-refresh")
                        .size_8()
                        .px_0()
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(hover))
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(Refresh), cx)),
                )
            })
    }

    fn lyrics_toggle(&self, open: bool, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("sidebar-right-toggle")
                    .ghost()
                    .small()
                    .icon(match open {
                        true => "icons/panel-right-close.svg",
                        false => "icons/panel-right-open.svg",
                    })
                    .tooltip("nav-sidebar-right")
                    .aria_expanded(open)
                    .on_click(
                        cx.listener(|_, _, _, cx| cx.emit(TitleBarEvent::ToggleSidebarRight)),
                    ),
            )
    }

    /// The account button and the menu it opens: managing the YouTube Music accounts, then
    /// History and Settings. With one service there is nothing to switch between here.
    fn account(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_none()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.account_menu.picker(&self.popovers, cx))
    }

    /// The thin upright rule that sets the account and sidebar segment apart from the controls
    /// of the current screen.
    fn segment_rule(cx: &App) -> impl IntoElement {
        let theme = cx.theme();

        div()
            .flex_none()
            .w(SEGMENT_RULE)
            .h(theme.metrics.control_small / 2.)
            .mx_1()
            .bg(theme.border)
    }

    fn toggle(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let icon = match self.options.sidebar_open {
            true => "icons/panel-left-close.svg",
            false => "icons/panel-left-open.svg",
        };

        div()
            .flex()
            .flex_none()
            .items_center()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                Button::new("sidebar-toggle")
                    .ghost()
                    .flex()
                    .small()
                    .icon(icon)
                    .tooltip("nav-sidebar")
                    .aria_expanded(self.options.sidebar_open)
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(TitleBarEvent::ToggleSidebar))),
            )
    }
}

impl TitleBar {
    /// The start of the bar for `mode`: the history buttons at the sidebar's edge, the way out
    /// of settings, or the player's close button and where its music comes from.
    fn lead(&mut self, mode: Mode, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let lead = div().flex().flex_none().items_center().gap_1();
        let lead = match mode {
            Mode::Browse => lead.ml_auto().child(self.history(cx)),
            Mode::Settings => lead
                .gap_2()
                .child(stopping(
                    Button::new("settings-done")
                        .secondary()
                        .small()
                        .icon("icons/chevron-left.svg")
                        .label(t!("settings-done"))
                        .on_click(|_, _, cx| router::leave_settings(cx)),
                ))
                .child(
                    div()
                        .text_size(theme.text(Text::Small))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .child(t!("nav-settings")),
                ),
            Mode::Player => {
                let from = Maple::global(cx)
                    .playback
                    .read(cx)
                    .shown_queue(cx)
                    .origin(cx)
                    .and_then(|origin| origin.name);
                lead.min_w_0()
                    .child(stopping(
                        Button::new("player-close")
                            .ghost()
                            .small()
                            .icon("icons/chevron-down.svg")
                            .tooltip("player-collapse")
                            .on_click(|_, _, cx| Expanded::close(cx)),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .max_w(match narrow {
                                true => FROM_MAX_NARROW,
                                false => FROM_MAX,
                            })
                            .truncate()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(match from {
                                Some(name) => format!("{} {name}", t!("player-playing-from")),
                                None => t!("player-playing-from-queue").to_string(),
                            }),
                    )
            }
        };
        lead.into_any_element()
    }
}

impl Render for TitleBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let height = ui::snapped(theme.metrics.title_bar, window);
        let navigation = self.options.navigation;
        let sidebar_right = self
            .options
            .sidebar_right
            .filter(|_| SidebarRight::available(window));
        let content = self.options.content.clone();
        // The search field is part of the navigation chrome, so the sign-in screen has none, and
        // the Search page brings its own field, so the bar's one steps aside there.
        let on_search = matches!(self.navigation.read(cx).current(), Destination::Search);
        // shortcut: narrower than the field's room the bar has no search at all (the sidebar's
        // pages stay reachable); bring back a compact search there once small windows get a pass
        let folded = !super::Chrome::window_room(window).fits(ui::Room::Wide);
        let search = self
            .options
            .navigation
            .then(|| Powerbar::installed(cx))
            .flatten()
            .filter(|_| !on_search && !folded);
        let centring = match folded {
            true => Pixels::ZERO,
            false => self.centring,
        };
        let sidebar_width = self.options.sidebar_width;
        let narrow = !super::Chrome::window_room(window).fits(ui::Room::Roomy);
        let mode = match (
            crate::chrome::expanded_shown(cx),
            self.navigation.read(cx).current().in_settings(),
        ) {
            _ if !navigation => Mode::Browse,
            (true, _) => Mode::Player,
            (false, true) => Mode::Settings,
            (false, false) => Mode::Browse,
        };
        // The search field belongs to browsing and settings; the player's tabs take its place.
        let search = search.filter(|_| mode != Mode::Player);
        let column = navigation && self.options.sidebar_column;
        let window_fullscreen = window.is_fullscreen();
        let settings = self.settings.read(cx);
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let controls =
            matches!(window.window_decorations(), Decorations::Client { .. }) && !window_fullscreen;
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let controls = settings.window_controls() && !window_fullscreen;
        // Fullscreen hides the traffic lights, so the toggle sits as far from the left edge as
        // the right sidebar's toggle does from the right.
        let inset = traffic_lights_inset(settings, height).filter(|_| !window_fullscreen);
        let decorated = cfg!(not(target_os = "macos")) && controls;
        // Windows always draws its standard controls on the right; the options are hidden there.
        let leading = decorated && !cfg!(target_os = "windows") && settings.controls_on_left();
        #[cfg(not(target_os = "macos"))]
        let traffic_light = !cfg!(target_os = "windows") && settings.traffic_light_controls();
        #[cfg(target_os = "macos")]
        let traffic_light = false;
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(settings, cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<Pixels> = None;

        div()
            .id("title-bar")
            .role(Role::Banner)
            .flex()
            .items_center()
            .w_full()
            .h(height)
            .flex_none()
            .when_some(radius, |this, radius| this.rounded_t(radius))
            // Over the expanded player the bar is see-through, so the player's wash runs to the top.
            .map(|this| match mode == Mode::Player {
                true => this,
                false => this.when(!self.options.transparent && !theme.transparent, |this| {
                    this.bg(theme.background)
                }),
            })
            // The height is a border box, so a bar that drops its border centres its controls
            // one pixel lower than one that keeps it. The edge is always an edge; only its
            // colour goes, and fullscreen's controls land where the workspace's do.
            .border_b_1()
            .border_color(match self.options.border {
                true => theme.title_bar_border,
                false => gpui::transparent_black(),
            })
            .window_control_area(gpui::WindowControlArea::Drag)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    |this, event: &MouseDownEvent, window, _| match event.click_count {
                        1 => this.grabbed = true,
                        2 if !SYSTEM_ZOOMS => titlebar_double_click(window),
                        _ => {}
                    },
                ),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.grabbed = false),
            )
            .on_mouse_down_out(cx.listener(|this, _: &MouseDownEvent, _, _| this.grabbed = false))
            .on_mouse_move(cx.listener(|this, _: &MouseMoveEvent, window, _| {
                if this.grabbed {
                    this.grabbed = false;
                    window.start_window_move();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h_full()
                    .items_center()
                    // Beside the full sidebar this segment is the sidebar's own top, its edge
                    // and colour carried up to the window's.
                    .when(column, |this| {
                        this.border_r_1()
                            .border_color(theme.sidebar_border)
                            .when_some(radius, |this, radius| this.rounded_tl(radius))
                            .map(|this| match mode == Mode::Player {
                                true => ui::backdrop_glass(this, cx),
                                false => {
                                    this.when(!theme.transparent, |this| this.bg(theme.sidebar))
                                }
                            })
                    })
                    .map(|this| match (leading, inset) {
                        (true, _) => this.pl_2(),
                        (false, Some(inset)) => this.pl(inset),
                        (false, None) => this.pl_3(),
                    })
                    // The sidebar toggle sits as close to the history buttons as they sit to
                    // each other.
                    .map(|this| match navigation {
                        true => this.pr_1(),
                        false => this.pr_3(),
                    })
                    .gap_1()
                    .when(leading, |this| {
                        this.child(window_controls(true, traffic_light))
                    })
                    // The toggle only brings back a sidebar that is closed, folded or pushed
                    // out by a narrow window; the full one is closed by dragging its edge.
                    .when(navigation && !column, |this| this.child(self.toggle(cx)))
                    // The history buttons sit at the sidebar's right edge, or right after the
                    // toggle when the sidebar is closed or folded.
                    .when(navigation, |this| {
                        this.min_w(sidebar_width).child(self.lead(mode, narrow, cx))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .map(|this| match centring > Pixels::ZERO {
                        true => this.ml(centring),
                        false => this.mr(-centring),
                    })
                    .on_children_prepainted({
                        let this = cx.entity();
                        move |bounds, window, cx| {
                            // The middle is a spacer, the field, a spacer and the page controls.
                            // A bar with no field, or one folded to the icon, is not centred.
                            let [start, _, _, controls] = bounds.as_slice() else {
                                return;
                            };
                            let (left, right) = (start.left(), controls.left());
                            this.update(cx, |bar, cx| match folded {
                                true if bar.centring != Pixels::ZERO => {
                                    bar.centring = Pixels::ZERO;
                                    cx.notify();
                                }
                                true => {}
                                false => bar.centre(left, right, window, cx),
                            });
                        }
                    })
                    // Two equal spacers hold the search field in the middle of the gap the page
                    // controls leave, and the field narrows before it runs into them.
                    .child(div().flex_1().min_w_0())
                    .when_some(search, |this, search| {
                        this.child(div().flex().min_w_0().child(search))
                    })
                    .when(mode == Mode::Player, |this| {
                        this.child(lifted(
                            div()
                                .flex()
                                .flex_none()
                                .occlude()
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .child(crate::chrome::player_tabs(narrow, cx)),
                            "title-bar-tabs",
                            mode,
                            cx,
                        ))
                    })
                    .child(div().flex_1().min_w_0())
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .when(mode == Mode::Player, |this| {
                                this.child(stopping(
                                    Button::new("player-search")
                                        .ghost()
                                        .small()
                                        .icon("icons/search.svg")
                                        .tooltip("common-search")
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(TogglePowerbar), cx)
                                        }),
                                ))
                            })
                            .when(navigation, |this| {
                                this.child(
                                    div()
                                        .flex_none()
                                        .occlude()
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                            cx.stop_propagation()
                                        })
                                        .child(self.downloads.clone()),
                                )
                            })
                            .map(|this| match (mode, navigation, content) {
                                (Mode::Player, ..) => this,
                                (Mode::Browse, true, Some(content)) => {
                                    this.child(content).child(Self::segment_rule(cx))
                                }
                                (_, _, content) => this.children(content),
                            }),
                    )
                    .map(|this| match navigation || sidebar_right.is_some() {
                        true => this.pr_1(),
                        false => this.pr_3(),
                    }),
            )
            .when(navigation || sidebar_right.is_some(), |this| {
                let sidebar_right = sidebar_right.filter(|_| mode != Mode::Settings);
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .pr_3()
                        .when(navigation && mode == Mode::Browse, |this| {
                            this.child(self.account(cx))
                        })
                        .when_some(sidebar_right, |this, open| {
                            this.child(self.lyrics_toggle(open, cx))
                        }),
                )
            })
            .when(decorated && !leading, |this| {
                this.child(
                    div()
                        .flex_none()
                        .when(cfg!(target_os = "windows") && !traffic_light, |this| {
                            this.h_full().self_stretch()
                        })
                        .when(!cfg!(target_os = "windows") || traffic_light, |this| {
                            this.pr_2()
                        })
                        .child(window_controls(false, traffic_light)),
                )
            })
    }
}

/// Where AppKit's traffic lights sit for the current settings and a title bar of `height`,
/// measured from the window's top-left corner. They are centred in the bar and kept as far from
/// the left edge as from the top, which centres them in the corner, with a little more room for
/// round corners. Hidden controls are moved off the window, since AppKit rebuilds them.
#[cfg(target_os = "macos")]
pub fn traffic_lights(settings: &AppSettings, height: Pixels) -> gpui::Point<Pixels> {
    let left = match settings.window_controls() {
        true => traffic_lights_left(settings, height),
        false => gpui::px(TRAFFIC_LIGHTS_HIDDEN),
    };
    gpui::point(left, traffic_lights_offset(height))
}

#[cfg(target_os = "macos")]
fn traffic_lights_left(settings: &AppSettings, height: Pixels) -> Pixels {
    let pad = match settings.window_rounding() {
        ui::Rounding::Round => gpui::px(TRAFFIC_LIGHTS_ROUND_PAD),
        _ => Pixels::ZERO,
    };
    traffic_lights_offset(height) + pad
}

#[cfg(target_os = "macos")]
fn traffic_lights_offset(height: Pixels) -> Pixels {
    let room = height - gpui::px(TITLE_BAR_BORDER + TRAFFIC_LIGHTS_SIZE);
    room / 2.
}

/// How far past the traffic lights the title bar's content starts while macOS shows them, or
/// `None` when it takes the same padding as the right edge.
fn traffic_lights_inset(settings: &AppSettings, height: Pixels) -> Option<Pixels> {
    #[cfg(target_os = "macos")]
    if settings.window_controls() {
        return Some(traffic_lights_left(settings, height) + gpui::px(TRAFFIC_LIGHTS_SPAN));
    }
    #[cfg(not(target_os = "macos"))]
    let _ = (settings, height);
    None
}

fn window_controls(leading: bool, traffic_light: bool) -> AnyElement {
    match traffic_light {
        true => TrafficLightControls::new(leading).into_any_element(),
        false => WindowControls::new(leading).into_any_element(),
    }
}

/// Runs the title bar's double-click action. macOS performs the action set in System Settings;
/// the window zooms everywhere else, since there is no such preference.
fn titlebar_double_click(window: &Window) {
    #[cfg(target_os = "macos")]
    window.titlebar_double_click();
    #[cfg(not(target_os = "macos"))]
    window.zoom_window();
}

/// Lets a control in the bar take a press without the press starting a window drag.
fn stopping(control: impl IntoElement) -> impl IntoElement {
    div()
        .flex_none()
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(control)
}

/// Fades the player's tabs in from just below their place when the player opens. Only the tabs
/// fade: the other groups stay put, so a key action that swaps the bar's mode never replays it.
/// The id carries the mode; reduced motion shows the group at once.
fn lifted(group: gpui::Div, id: &'static str, mode: Mode, cx: &App) -> AnyElement {
    if cx.reduce_motion() {
        return group.into_any_element();
    }
    group
        .with_animation(
            ElementId::NamedInteger(id.into(), mode as u64),
            Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
            |group, progress| {
                group
                    .relative()
                    .top(LIFT * (1. - progress))
                    .opacity(progress)
            },
        )
        .into_any_element()
}
