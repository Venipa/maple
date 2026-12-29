#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use gpui::Decorations;
use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, App, Window, deferred, div, px, rems};
use gpui::{
    AnyView, Context, Entity, EventEmitter, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Render,
};
use ui::TrafficLightControls;
use ui::WindowControls;
use ui::{ActiveTheme as _, Button, Popovers, Spinner, Text};

use crate::chrome::SidebarRight;
use crate::chrome::account_menu::AccountMenu;
use crate::chrome::downloads::DownloadsButton;
use crate::shared::powerbar::Powerbar;
use i18n::t;
use input::{Refresh, TogglePowerbar, ToggleSidebar};
use router::{Destination, Navigation};
use state::{AppSettings, Maple};

const SYSTEM_ZOOMS: bool = cfg!(target_os = "windows");
/// Whether back and forward lead the bar from the left. macOS keeps them at the sidebar's edge,
/// clear of the traffic lights.
const LEADS: bool = cfg!(not(target_os = "macos"));
/// The paint order that keeps the window controls over the settings backdrop, which is deferred
/// at the default order.
const ABOVE_BACKDROP: usize = 1;
/// The rule between the current screen's controls and the account and sidebar segment.
const SEGMENT_RULE: Pixels = px(1.);
/// The breathing space centring leaves on each side of the search field.
const MIN_SIDE: Pixels = px(12.);
/// The widest the player's "Playing from" label draws before it truncates, so the tabs and the
/// window controls keep their room.
const FROM_MAX: Pixels = px(220.);
/// The same label's width in a window narrower than `Room::Roomy`.
const FROM_MAX_NARROW: Pixels = px(96.);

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
    /// The width the left sidebar occupies, which the history buttons right-align within on
    /// macOS.
    pub sidebar_width: Pixels,
    /// Whether the full sidebar stands beside the content, so the bar's left segment continues
    /// it to the top.
    pub sidebar_column: bool,
    /// Whether the listener has hidden the left sidebar, which puts its toggle before refresh.
    pub sidebar_closed: bool,
    pub sidebar_right: Option<bool>,
    pub border: bool,
    pub content: Option<AnyView>,
    /// Lets Immersive's ambient background show through behind the controls.
    pub transparent: bool,
}

impl Default for TitleBarOptions {
    fn default() -> Self {
        Self {
            navigation: false,
            sidebar_width: Pixels::ZERO,
            sidebar_column: false,
            sidebar_closed: false,
            sidebar_right: None,
            border: true,
            content: None,
            transparent: false,
        }
    }
}

/// What the bar is for. Each mode holds only the controls that work there: browsing has the
/// history, search and account; the expanded player where its music comes from and a search
/// button. Settings open in a dialog under the bar, which keeps browsing's controls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Player,
}

pub(crate) enum TitleBarEvent {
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
    /// Whether anything is downloading, which puts the downloads button in the bar.
    downloading: bool,
    /// The account menu's group, so it closes when another of the bar's menus opens.
    popovers: Popovers,
    /// The account menu's submenus and scrollbars.
    account_menu: AccountMenu,
    /// The margin left (positive) or right (negative) of the search field that lands it on the
    /// window's centre, whatever the controls on either side take. Measured from the field's own
    /// place, so it settles in a frame or two.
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
        // the downloads button takes room only while something downloads; its progress ticks
        // redraw it alone
        let downloads = Maple::global(cx).downloads.clone();
        let uploads = Maple::global(cx).uploads.clone();
        let downloading = transferring(cx);
        cx.observe(&downloads, Self::transfers_changed).detach();
        cx.observe(&uploads, Self::transfers_changed).detach();
        let chrome = super::Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        // refresh is an advanced action, shown while Shift is held
        cx.observe_global::<ui::Advanced>(|_, cx| cx.notify())
            .detach();
        cx.observe_global::<crate::chrome::Expanded>(|_, cx| cx.notify())
            .detach();
        cx.observe(&Maple::global(cx).session.clone(), |_, _, cx| cx.notify())
            .detach();
        // the notice chips beside the account follow the update and the system requirements
        cx.observe(&Maple::global(cx).updates.clone(), |_, _, cx| cx.notify())
            .detach();
        cx.observe(&Maple::global(cx).requirements.clone(), |_, _, cx| {
            cx.notify()
        })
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
            downloading,
            popovers: Popovers::default(),
            account_menu: AccountMenu::new(cx),
            centring: Pixels::ZERO,
        }
    }

    /// Takes the edges of the free gap the search field sits in, from the history buttons to the
    /// page controls, and sets the margin that lands the field's centre on the window's. A
    /// gap too narrow to give up that much keeps the field in its middle instead, narrowed if it
    /// must, so nothing is pushed over the controls. The room is reckoned with the field's full
    /// width rather than the width it drew at, so a field that narrows never moves the answer.
    fn centre(&mut self, left: Pixels, right: Pixels, window: &Window, cx: &mut Context<Self>) {
        // A left margin shifts the first spacer's start, so undo it to get the natural edge; the
        // page controls never move. Then solve in one step: a left margin `m` (or right margin
        // `-m`) centres the field when `m = W - L - R`. Solving it directly instead of nudging
        // toward it keeps the field still: a nudge changes the span it is measured against, so
        // it never settled. One flex gap comes before the field and two after it, which puts it
        // half a gap left of the span's middle, so R gives up one gap.
        let left = left - self.centring.max(Pixels::ZERO);
        let right = right - rems(0.25).to_pixels(window.rem_size());
        let field = crate::shared::powerbar::field_width(window);
        let room = (right - left - field - MIN_SIDE * 2.).max(Pixels::ZERO);
        let next = (window.viewport_size().width - left - right).clamp(-room, room);
        if (next - self.centring).abs() > px(0.5) {
            self.centring = next;
            cx.notify();
        }
    }

    /// Puts the downloads button in the bar, or takes it out, as downloads and uploads start and
    /// end.
    fn transfers_changed<T>(&mut self, _: Entity<T>, cx: &mut Context<Self>) {
        let downloading = transferring(cx);
        if self.downloading == downloading {
            return;
        }
        self.downloading = downloading;
        if !downloading {
            self.downloads.update(cx, |button, _| button.reset());
        }
        cx.notify();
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

    /// Back and forward, the left sidebar's toggle while it is hidden, and refresh as an advanced
    /// action while `advanced`.
    fn history(&mut self, advanced: bool, cx: &mut Context<Self>) -> impl IntoElement {
        if self.busy.as_ref().is_some_and(|busy| !busy(cx)) {
            self.busy = None;
        }
        let refreshing = self.busy.is_some();
        let hover = cx.theme().sidebar_accent;
        let navigation = self.navigation.read(cx);
        let (can_back, can_forward) = (navigation.can_go_back(), navigation.can_go_forward());
        let refreshes = navigation.current().refreshes();
        let closed = self.options.sidebar_closed;
        let back = self.navigation.clone();
        let forward = self.navigation.clone();

        div()
            .id("titlebar-history")
            .role(Role::Toolbar)
            .aria_label(i18n::lookup("nav-trail", None))
            .flex()
            .items_center()
            .gap_1()
            // each button takes its own press, so the gap between still drags the window
            .flex_none()
            .child(stopping(
                Button::new("history-back")
                    .ghost()
                    .icon("icons/chevron-left.svg")
                    .tooltip("nav-back")
                    .disabled(!can_back)
                    .small()
                    .when(can_back, |button| {
                        button
                            .hover(move |style| style.bg(hover))
                            .active(move |style| style.bg(hover))
                    })
                    .quiet()
                    .on_click(move |_, _, cx| {
                        back.update(cx, |navigation, cx| navigation.back(cx))
                    }),
            ))
            .child(stopping(
                Button::new("history-forward")
                    .ghost()
                    .icon("icons/chevron-right.svg")
                    .tooltip("nav-forward")
                    .disabled(!can_forward)
                    .small()
                    .when(can_forward, |button| {
                        button
                            .hover(move |style| style.bg(hover))
                            .active(move |style| style.bg(hover))
                    })
                    .quiet()
                    .on_click(move |_, _, cx| {
                        forward.update(cx, |navigation, cx| navigation.forward(cx))
                    }),
            ))
            // a hidden sidebar has no edge left to drag, so it comes back from here
            .when(closed, |history| {
                history.child(stopping(
                    Button::new("sidebar-toggle")
                        .ghost()
                        .icon("icons/panel-left-open.svg")
                        .tooltip("nav-sidebar")
                        .aria_expanded(false)
                        .small()
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(hover))
                        .quiet()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ToggleSidebar), cx)
                        }),
                ))
            })
            .when(refreshes && advanced, |history| {
                history.child(stopping(
                    Button::new("history-refresh")
                        .ghost()
                        .map(|button| match refreshing {
                            true => button.leading(Spinner::new("history-refreshing")),
                            false => button.icon("icons/refresh-cw.svg"),
                        })
                        .tooltip("app-refresh")
                        .small()
                        .hover(move |style| style.bg(hover))
                        .active(move |style| style.bg(hover))
                        .quiet()
                        .on_click(|_, window, cx| window.dispatch_action(Box::new(Refresh), cx)),
                ))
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
                    .quiet()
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
            .gap_1()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(super::notice::chips(&self.popovers, cx))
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
}

impl TitleBar {
    /// The start of the bar for `mode`: the history buttons, or where the player's music comes
    /// from.
    fn lead(
        &mut self,
        mode: Mode,
        narrow: bool,
        advanced: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let lead = div().flex().flex_none().items_center().gap_1();
        let lead = match mode {
            // macOS keeps its traffic lights on the left, so history waits at the sidebar's edge
            // there; elsewhere back and forward lead the bar
            Mode::Browse => lead
                .when(!LEADS, |lead| lead.ml_auto())
                .child(self.history(advanced, cx)),
            Mode::Player => {
                let from = Maple::global(cx)
                    .playback
                    .read(cx)
                    .shown_queue(cx)
                    .origin(cx)
                    .and_then(|origin| origin.name);
                // the player bar's own toggle closes the player, so the bar needs no close here
                lead.min_w_0().px_2().child(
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
        let theme = *cx.theme();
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
        let sidebar_width = self.options.sidebar_width;
        let narrow = !super::Chrome::window_room(window).fits(ui::Room::Roomy);
        let advanced = ui::Advanced::shown(window);
        // Settings open as a dialog whose backdrop covers the bar; only the window controls stay
        // above it until it closes.
        let locked = navigation && self.navigation.read(cx).current().in_settings();
        let mode = match navigation && crate::chrome::expanded_shown(cx) {
            true => Mode::Player,
            false => Mode::Browse,
        };
        // The search field belongs to browsing and settings; the player has none (its tabs are in
        // `chrome/expanded.rs`).
        let search = search.filter(|_| mode != Mode::Player);
        // with no field there is nothing to centre, so no margin left from before applies
        let centring = match search.is_some() {
            true => self.centring,
            false => Pixels::ZERO,
        };
        // the page's own controls belong to the page, which the player covers
        let content = content.filter(|_| mode == Mode::Browse);
        let downloading = navigation && self.downloading;
        // the rule needs a control before it to set apart from the account
        let ruled = navigation && (mode == Mode::Player || downloading || content.is_some());
        let column = navigation && self.options.sidebar_column;
        let window_fullscreen = window.is_fullscreen();
        let settings = self.settings.read(cx);
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let controls =
            matches!(window.window_decorations(), Decorations::Client { .. }) && !window_fullscreen;
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let controls = settings.window_controls() && !window_fullscreen;
        // Fullscreen hides the traffic lights, so the bar's lead sits as far from the left edge
        // as the right sidebar's toggle does from the right.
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
        let floating = super::Chrome::top(cx) > Pixels::ZERO;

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
            // Over a page that runs up under it the bar is hazed like the settings header.
            .map(|this| match (mode == Mode::Player, floating) {
                (true, _) | (false, true) => this,
                (false, false) => this
                    .when(!self.options.transparent && !theme.transparent, |this| {
                        this.bg(theme.background)
                    }),
            })
            // The height is a border box, so a bar that drops its border centres its controls
            // one pixel lower than one that keeps it. The edge is always an edge; only its
            // colour goes, and Immersive's controls land where the workspace's do.
            // A frosted bar over the page drops the edge: its shade and the sidebar's top would stop
            // above it and leave a light seam across the bar and a notch in the sidebar's edge.
            .when(!floating || self.options.border, |this| this.border_b_1())
            .border_color(match self.options.border {
                true => theme.title_bar_border,
                false => gpui::transparent_black(),
            })
            // A floating bar lies over the page, so its area takes the pointer from what passes under.
            .occlude()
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
            // What scrolls up under the floating bar blurs away in its own region's haze, so the
            // bar itself lays nothing over the page.
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h_full()
                    .items_center()
                    // Beside the full sidebar this segment is the sidebar's own top, its edge
                    // and colour carried up to the window's. A frosted bar is one surface across
                    // the window instead, with the sidebar running up under it.
                    .when(column && !floating, |this| {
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
                    .map(|this| match navigation {
                        true => this.pr_1(),
                        false => this.pr_3(),
                    })
                    .gap_1()
                    .when(leading, |this| {
                        this.child(window_controls(true, traffic_light, locked))
                    })
                    // The history buttons sit at the sidebar's right edge on macOS and at the
                    // left elsewhere, and over the player this segment says where the music is
                    // from instead. Settings have no history of their own, so they leave until
                    // closed.
                    .when(navigation, |this| {
                        this.min_w(sidebar_width).when(!locked, |this| {
                            this.child(self.lead(mode, narrow, advanced, cx))
                        })
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .items_center()
                    .on_children_prepainted({
                        let this = cx.entity();
                        move |bounds, window, cx| {
                            // The middle is a spacer, the field, a spacer and the page controls.
                            // A bar with no field is not centred.
                            let [start, _, _, controls] = bounds.as_slice() else {
                                return;
                            };
                            let (left, right) = (start.left(), controls.left());
                            this.update(cx, |bar, cx| bar.centre(left, right, window, cx));
                        }
                    })
                    // Two equal spacers hold the search field in the middle of the gap the page
                    // controls leave, one of them with the centring margin, and the field narrows
                    // before it runs into them.
                    .child(div().flex_1().min_w_0().ml(centring.max(Pixels::ZERO)))
                    .when_some(search, |this, search| {
                        this.child(div().flex().min_w_0().child(search))
                    })
                    .child(div().flex_1().min_w_0().mr((-centring).max(Pixels::ZERO)))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_1()
                            .when(downloading, |this| {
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
                            .children(content)
                            // last, where a page's own search button stands
                            .when(mode == Mode::Player, |this| {
                                this.child(stopping(
                                    Button::new("player-search")
                                        .ghost()
                                        .small()
                                        .quiet()
                                        .icon("icons/search.svg")
                                        .tooltip("common-search")
                                        .on_click(|_, window, cx| {
                                            window.dispatch_action(Box::new(TogglePowerbar), cx)
                                        }),
                                ))
                            })
                            .when(ruled, |this| this.child(Self::segment_rule(cx))),
                    )
                    .map(|this| match navigation || sidebar_right.is_some() {
                        true => this.pr_1(),
                        false => this.pr_3(),
                    }),
            )
            .when(navigation || sidebar_right.is_some(), |this| {
                this.child(
                    div().flex_none().pr_3().child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .when(navigation, |this| this.child(self.account(cx)))
                            .when_some(sidebar_right, |this, open| {
                                this.child(self.lyrics_toggle(open, cx))
                            }),
                    ),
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
                        .child(window_controls(false, traffic_light, locked)),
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

fn window_controls(leading: bool, traffic_light: bool, above: bool) -> AnyElement {
    let controls = match traffic_light {
        true => TrafficLightControls::new(leading).into_any_element(),
        false => WindowControls::new(leading).into_any_element(),
    };
    // the settings backdrop covers the bar, so the controls draw over it to stay in reach
    match above {
        true => deferred(controls)
            .with_priority(ABOVE_BACKDROP)
            .into_any_element(),
        false => controls,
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

/// Whether a song is downloading or a file is going up.
fn transferring(cx: &App) -> bool {
    let maple = Maple::global(cx);
    maple.downloads.read(cx).remaining().is_some() || maple.uploads.read(cx).sending().is_some()
}
