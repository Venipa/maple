use std::time::Duration;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyView, App, Context, Div, Entity, FocusHandle, Pixels, Render, StyleRefinement};
use gpui::{Window, deferred, div, px};
use input::WORKSPACE_CONTEXT;
use state::{AppSettings, Maple, Playback, Queue, SideTab};
use ui::{
    Activate, ActiveTheme as _, Deselect, Entrance, Fading as _, Listing, Remove, Rising as _,
    SelectNext, SelectPrevious, entering, shown_listing, veiled,
};

use crate::chrome::{
    Chrome, Expanded, ExpandedPlayer, ImmersiveStage, PlayerBar, SettingsForm, SettingsRail,
    SidebarLeft, SidebarRight, SwipeCue, TitleBarOptions,
};
use crate::shared::menus::CardMenu;
use crate::shells::Shell;

/// The settings dialog: at most this big over a page that keeps its own width, and this far from
/// the edges when it grows to the window for wide pages; its corner; and its groups' column.
const DIALOG_WIDTH: Pixels = px(960.);
const DIALOG_HEIGHT: Pixels = px(680.);
const DIALOG_MARGIN: Pixels = px(24.);
const DIALOG_WIDE_MARGIN: Pixels = px(14.);
const DIALOG_CORNER: Pixels = px(16.);
const DIALOG_RAIL: Pixels = px(220.);
/// How far the dim layer under the settings dialog blurs the window, as `ui::Modal`'s does; frosted
/// like it because the renderer draws frosted layers over plain fills.
const DIALOG_SCRIM_BLUR: Pixels = px(6.);

pub(crate) struct Workspace {
    sidebar: Entity<SidebarLeft>,
    player_bar: Entity<PlayerBar>,
    settings: Entity<AppSettings>,
    sidebar_right: Entity<SidebarRight>,
    /// The expanded player, drawn over the content area while it is open.
    expanded: Entity<ExpandedPlayer>,
    /// Immersive, which draws the expanded player over the whole window in its place.
    immersive: Entity<ImmersiveStage>,
    card_menu: Entity<CardMenu>,
    swipe_cue: Entity<SwipeCue>,
    content: AnyView,
    /// A screen's own header, floated over the top of the page and outside its transition.
    /// The page pads itself to start beneath it.
    header: Option<AnyView>,
    /// Whether the page is laid out cached. A page that redraws part of itself every frame is
    /// not, since a cached view that redraws builds every view in it again, and it caches its
    /// own parts instead.
    cached: bool,
    transition: Option<Entrance>,
    focus: FocusHandle,
    /// Settings, with their header, while they are open as a dialog over the page.
    dialog: Option<(AnyView, Option<AnyView>)>,
    /// The settings groups down the dialog's side.
    rail: Entity<SettingsRail>,
}

impl Workspace {
    pub fn new(
        playback: Entity<Playback>,
        queue: Entity<Queue>,
        content: AnyView,
        cx: &mut Context<Self>,
    ) -> Self {
        let sidebar = cx.new(SidebarLeft::new);
        let sidebar_right = cx.new(|cx| SidebarRight::new(queue.clone(), playback.clone(), cx));
        let expanded = cx.new(|cx| ExpandedPlayer::new(playback.clone(), queue.clone(), cx));
        let immersive = cx.new(|cx| ImmersiveStage::new(playback.clone(), expanded.clone(), cx));
        cx.observe_global::<Expanded>(|_, cx| cx.notify()).detach();
        let player_bar = cx.new(|cx| PlayerBar::new(playback.clone(), queue, cx));
        let settings = Maple::global(cx).settings.clone();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        let rail = cx.new(SettingsRail::new);
        // the dialog's page, list and search field follow the rail's state
        cx.observe(&rail, |_, _, cx| cx.notify()).detach();

        Self {
            sidebar,
            player_bar,
            settings,
            sidebar_right,
            expanded,
            immersive,
            card_menu: CardMenu::entity(cx),
            swipe_cue: cx.new(SwipeCue::new),
            content,
            header: None,
            cached: true,
            transition: None,
            focus: cx.focus_handle(),
            dialog: None,
            rail,
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    pub fn toggle_sidebar(&self, cx: &mut Context<Self>) {
        self.sidebar.update(cx, |sidebar, cx| sidebar.toggle(cx));
    }

    pub fn toggle_sidebar_right(&self, cx: &mut Context<Self>) {
        self.sidebar_right.update(cx, |panel, cx| panel.toggle(cx));
    }

    pub fn show_side(&self, tab: SideTab, cx: &mut Context<Self>) {
        self.sidebar_right
            .update(cx, |panel, cx| panel.show(tab, cx));
    }

    /// Opens the right sidebar on `tab` without closing it when it already shows there.
    pub fn reveal_side(&self, tab: SideTab, cx: &mut Context<Self>) {
        self.sidebar_right
            .update(cx, |panel, cx| panel.reveal(tab, cx));
    }

    /// Shows a page, with the header it wants above it or none, and laid out `cached` or not.
    /// The three arrive together so a header can never outlive its screen.
    pub fn set_content(
        &mut self,
        content: AnyView,
        header: Option<AnyView>,
        cached: bool,
        cx: &mut Context<Self>,
    ) {
        // Going to a page leaves the player, as a page opened over it would be hidden.
        Expanded::close(cx);
        self.content = content;
        self.header = header;
        self.cached = cached;
        cx.notify();
    }

    /// Hands the settings search to the dialog's group column.
    pub fn set_settings_search(&self, search: Entity<ui::Input>, cx: &mut Context<Self>) {
        self.rail.update(cx, |rail, cx| rail.set_search(search, cx));
    }

    /// Whether Settings are open in the dialog over the page.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// Opens Settings, with their header, in the dialog over the page, or closes it for `None`.
    pub fn set_dialog(
        &mut self,
        dialog: Option<(AnyView, Option<AnyView>)>,
        cx: &mut Context<Self>,
    ) {
        // only a plain open starts a narrow dialog on its list, one that names a page opens it
        let opening =
            self.dialog.is_none() && dialog.is_some() && router::trail(cx).read(cx).opened_plain();
        // a narrow dialog opens on its list, and a move within it is a pick from that list
        let shown = dialog.is_some();
        self.dialog = dialog;
        self.rail.update(cx, |rail, cx| match shown {
            true => rail.set_listing(opening, cx),
            false => rail.close_search(cx),
        });
        cx.notify();
    }

    /// The settings dialog over the page: a dim layer that closes Settings when clicked, and the
    /// dialog itself with the groups on its left and the page with its header on the right. It
    /// keeps to `DIALOG_WIDTH` by `DIALOG_HEIGHT` while pages keep their own width, and fills the
    /// window but for a margin while they stretch wide.
    fn dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let Some((page, header)) = self.dialog.clone() else {
            if cx
                .try_global::<crate::screens::settings::Framed>()
                .and_then(|framed| framed.0)
                .is_some()
            {
                cx.set_global(crate::screens::settings::Framed(None));
            }
            return None;
        };
        let theme = *cx.theme();
        let viewport = window.viewport_size();
        // The dialog keeps the same gap above and below, never less than the title bar's height,
        // so it stands centred in the window. It ignores the page width setting: that widens
        // pages, never settings.
        let form = SettingsForm::of(window);
        let narrow = form == SettingsForm::Narrow;
        let title_bar = theme.metrics.title_bar;
        let wide = gpui::size(
            viewport.width - DIALOG_WIDE_MARGIN * 2.,
            viewport.height - title_bar.max(DIALOG_WIDE_MARGIN) * 2.,
        );
        let size = match form {
            // below the title bar, edge to edge
            SettingsForm::Narrow => gpui::size(
                viewport.width,
                (viewport.height - title_bar).max(Pixels::ZERO),
            ),
            SettingsForm::Icons => wide,
            SettingsForm::Full => gpui::size(
                DIALOG_WIDTH.min(viewport.width - DIALOG_MARGIN * 2.),
                DIALOG_HEIGHT.min(viewport.height - title_bar.max(DIALOG_MARGIN) * 2.),
            ),
        };
        let rail_width = match form {
            SettingsForm::Full => DIALOG_RAIL,
            SettingsForm::Icons => SettingsRail::icons_width(window, cx),
            SettingsForm::Narrow => Pixels::ZERO,
        };
        let main = (size.width - rail_width).max(Pixels::ZERO);
        let (listing, search_open, searching) = {
            let rail = self.rail.read(cx);
            (rail.listing(), rail.search_open(), rail.searching(cx))
        };
        let framed = cx
            .try_global::<crate::screens::settings::Framed>()
            .and_then(|framed| framed.0);
        if framed != Some(main) {
            cx.set_global(crate::screens::settings::Framed(Some(main)));
        }

        // Anchored to the window and deferred, like `ui::Modal`, so the sidebar and the floating
        // player bar cannot paint over it. The backdrop covers the title bar too, and the dialog
        // centres in the window; the window controls draw above the backdrop.
        let frame = div()
            .w(viewport.width)
            .h(viewport.height)
            .flex()
            .map(|frame| match narrow {
                true => frame.items_end(),
                false => frame.items_center(),
            })
            .justify_center()
            .child(
                div()
                    .id("settings-scrim")
                    .absolute()
                    .inset_0()
                    .bg(theme.overlay)
                    .when(ui::blurring(cx), |scrim| {
                        scrim.backdrop_blur(DIALOG_SCRIM_BLUR)
                    })
                    .occlude()
                    .on_click(|_, _, cx| router::leave_settings(cx))
                    .map(|scrim| {
                        // fades in and, once Settings close, out where it stands
                        ui::Linger::new("settings-scrim-leave", scrim.fading("settings-scrim-in"))
                            .fading()
                    }),
            )
            // over the title bar the backdrop still moves the window, rather than closing
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(theme.metrics.title_bar)
                    .occlude()
                    .window_control_area(gpui::WindowControlArea::Drag)
                    .on_mouse_down(gpui::MouseButton::Left, |_, window, _| {
                        window.start_window_move()
                    }),
            )
            .child(
                div()
                    .id("settings-dialog")
                    .role(Role::Dialog)
                    .aria_label(i18n::lookup("nav-settings", None))
                    .relative()
                    .flex()
                    .w(size.width)
                    .h(size.height)
                    .overflow_hidden()
                    // the narrow dialog is the window itself, with no frame around it
                    .when(!narrow, |dialog| {
                        dialog
                            .rounded(DIALOG_CORNER)
                            .border_1()
                            .border_color(theme.border)
                            .shadow_lg()
                    })
                    .occlude()
                    .map(|dialog| ui::popover_surface(dialog, cx))
                    .map(|dialog| match narrow {
                        true => dialog.flex_col().child(self.narrow(
                            page,
                            header,
                            (listing, searching),
                            cx,
                        )),
                        false => dialog
                            .child(
                                div()
                                    .flex_none()
                                    .w(rail_width)
                                    .h_full()
                                    .border_r_1()
                                    .border_color(theme.border)
                                    .child(self.rail.clone()),
                            )
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
                                    // the icon rail has no room for the field, so it opens above the page
                                    .when(
                                        search_open || (searching && form == SettingsForm::Icons),
                                        |main| {
                                            main.children(
                                                self.rail.read(cx).field().map(|field| {
                                                    field.pr(theme.metrics.field * 1.5)
                                                }),
                                            )
                                        },
                                    )
                                    .child(page_area(page, header))
                                    .child(
                                        div().absolute().top_3().right_3().child(close_button()),
                                    ),
                            ),
                    })
                    // rises in and leaves the way it came, like `ui::Modal`'s panel
                    .map(|dialog| {
                        ui::Linger::new(
                            "settings-dialog-leave",
                            dialog.rising("settings-dialog-rise"),
                        )
                    }),
            );
        Some(
            deferred(
                gpui::anchored()
                    .position(gpui::point(Pixels::ZERO, Pixels::ZERO))
                    .child(frame),
            )
            .into_any_element(),
        )
    }

    /// The narrow dialog's single column: a bar with the close button and, on a page, Back, then
    /// the section list under the search field, or the page. A search shows its results in place
    /// of the list.
    fn narrow(
        &self,
        page: AnyView,
        header: Option<AnyView>,
        (listing, searching): (bool, bool),
        cx: &App,
    ) -> Div {
        let showing_list = listing;
        let rail = self.rail.clone();
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_3()
                    .pb_0()
                    .child(match showing_list {
                        true => ui::heading(i18n::lookup("nav-settings", None), cx)
                            .px_1()
                            .into_any_element(),
                        false => ui::Button::new("settings-list-back")
                            .ghost()
                            .small()
                            .icon("icons/chevron-left.svg")
                            .label(i18n::lookup("settings-back", None))
                            .tint(cx.theme().muted_foreground)
                            .on_click(move |_, _, cx| {
                                rail.update(cx, |rail, cx| rail.set_listing(true, cx))
                            })
                            .into_any_element(),
                    })
                    .child(close_button()),
            )
            .when(showing_list, |column| {
                column.children(self.rail.read(cx).field())
            })
            .child(match (showing_list, searching) {
                (true, false) => div()
                    .flex_1()
                    .min_h_0()
                    .child(self.rail.clone())
                    .into_any_element(),
                _ => page_area(page, header).into_any_element(),
            })
    }

    pub fn reveal_content(&mut self, cx: &mut Context<Self>) -> Duration {
        if cx.reduce_motion() {
            self.transition = None;
            return Duration::ZERO;
        }

        let entrance = Entrance::start();
        self.transition = Some(entrance);
        cx.notify();
        entrance.span()
    }

    pub fn finish_transition(&mut self, cx: &mut Context<Self>) {
        if self.transition.take().is_some() {
            cx.notify();
        }
    }

    fn hidden(&mut self, window: &mut Window, cx: &Context<Self>) -> f32 {
        if cx.reduce_motion() {
            self.transition = None;
            return 0.;
        }
        let Some(transition) = self.transition else {
            return 0.;
        };
        if transition.running() {
            window.request_animation_frame();
        }
        transition.hidden()
    }
}

impl Shell for Workspace {
    fn title_bar(&self, content: Option<AnyView>, cx: &App) -> TitleBarOptions {
        // Immersive keeps only the window controls, over the moving background.
        if crate::chrome::expanded_shown(cx) && Expanded::immersive(cx) {
            return TitleBarOptions {
                border: false,
                transparent: crate::shared::ambient::shown(cx),
                ..TitleBarOptions::default()
            };
        }
        // While the expanded player is open the right sidebar is not drawn, and the toggle folds
        // the player's tabs column instead.
        let sidebar_right = match Expanded::is_open(cx) {
            true => !Expanded::folded(cx),
            false => self.sidebar_right.read(cx).is_open(),
        };
        TitleBarOptions {
            navigation: true,
            sidebar_width: self.sidebar.read(cx).occupied_width(),
            sidebar_column: self.sidebar.read(cx).column(),
            sidebar_closed: self.sidebar.read(cx).closed(),
            sidebar_right: Some(sidebar_right),
            // The bar and the page are one surface; only the sidebar's edge runs up through it.
            border: false,
            content,
            transparent: false,
        }
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dialog = self.dialog(window, cx);
        // The right sidebar is paused while the expanded player is open: nothing is drawn or
        // reserved for it, and its open state comes back when it closes. Settings open in a
        // dialog over the page, which keeps it.
        let paused = crate::chrome::expanded_shown(cx);
        let right = match paused {
            true => gpui::Pixels::ZERO,
            false => self.sidebar_right.read(cx).occupied_width(window),
        };
        let reserved = match paused {
            true => gpui::Pixels::ZERO,
            false => self.sidebar_right.read(cx).reserved_width(),
        };
        self.sidebar
            .update(cx, |sidebar, cx| sidebar.adapt(reserved, window, cx));
        // Immersive fades the sidebar and the player bar away and gives the player their room.
        let immersive = crate::chrome::expanded_shown(cx) && Expanded::immersive(cx);
        let turning = Expanded::turning(cx);
        if turning < 1. {
            window.request_animation_frame();
        }
        // The chrome is drawn uncached while it fades, since a cached view replays the opacity
        // it was first painted with.
        let fading_in = (!immersive && turning < 1.).then_some(turning);
        let fading_out = (immersive && turning < 1.).then_some(1. - turning);
        let (left, overlay_width) = match immersive {
            true => (Pixels::ZERO, Pixels::ZERO),
            false => (
                self.sidebar.read(cx).occupied_width(),
                self.sidebar.read(cx).overlay_width(),
            ),
        };
        Chrome::publish(left, right, reserved, cx);
        let covered = !paused && self.sidebar_right.read(cx).covers_content(window);
        let overlay = self.sidebar.read(cx).overlays();
        let bar_height = PlayerBar::height(window, cx);
        let underlap = self.settings.read(cx).player_bar_translucent();
        let bottom = match (immersive, underlap) {
            (true, _) => ImmersiveStage::dock_height(cx),
            (false, true) => bar_height,
            (false, false) => Pixels::ZERO,
        };
        Chrome::set_bottom(bottom, cx);
        // A cached view is laid out from the style given here and its own root
        // style is never consulted, so it can only be cached while it is in the
        // flow at a width this knows: an overlaid sidebar places itself, and a
        // closed one hides itself and takes no space at all.
        let sidebar_width = self.sidebar.read(cx).occupied_width();
        let sidebar = match overlay || sidebar_width == gpui::Pixels::ZERO || fading_in.is_some() {
            true => self.sidebar.clone().into_any_element(),
            false => self
                .sidebar
                .clone()
                .cached(StyleRefinement::default().w(sidebar_width).h_full())
                .into_any_element(),
        };
        // The header is cached at the height it last measured, so a page that redraws every
        // frame leaves it be. Until it has measured itself it is laid out as it is.
        let top = crate::screens::settings::Layout::of(window, cx);
        let header = self.header.clone().map(|header| match top.measured {
            true => header
                .cached(StyleRefinement::default().w_full().h(top.header))
                .into_any_element(),
            false => header.into_any_element(),
        });
        let hidden = self.hidden(window, cx);
        let player = crate::chrome::expanded_shown(cx);
        // With blur on, the page stays under the open player, which frosts over it.
        let page = !player || crate::chrome::expanded_frosted(immersive, cx);
        take_keyboard(&self.focus, window, cx);
        // A closed player still sinks away over the page for a moment.
        let leaving = Expanded::leaving(cx);
        if leaving {
            window.request_animation_frame();
        }
        // The scrim is what fades the outgoing page: it is the page's own colour at
        // full strength, so covering the content with it costs no layout and the
        // content view keeps its cache. A see-through window has no such colour. The
        // scrim would be one more translucent layer over the one the root already
        // paints, and the content area would sit visibly darker than the chrome
        // around it for the length of the transition — a quad can only add coverage,
        // never replace it. There the content carries the fade itself, which is the
        // same curve at the price of leaving the cached layout path while it runs.
        let dissolving = cx.theme().transparent;
        let scrim = match dissolving {
            true => 0.,
            false => hidden,
        };
        let backdrop = cx.theme().background;
        // That price has to be paid for real, not merely accepted: opacity is baked
        // into a primitive as it is painted, and a cached view replays its primitives
        // until something notifies it, so a fading page that stayed cached would be
        // recorded on the first frame, nearly clear, and replayed that way long after
        // the transition had ended. While it carries its own fade the content is
        // rendered uncached. Every screen sizes its root `size_full`, so the layout
        // is the one the cache would have used, and only the frames of the
        // transition pay for the render.
        let content = match (dissolving && hidden > 0.) || !self.cached {
            true => self.content.clone().into_any_element(),
            false => self
                .content
                .clone()
                .cached(StyleRefinement::default().size_full())
                .into_any_element(),
        };

        div()
            .id("workspace")
            .role(Role::Main)
            .relative()
            .flex()
            .flex_col()
            .w_full()
            .flex_1()
            .min_h_0()
            .key_context(super::shell_context(WORKSPACE_CONTEXT))
            .track_focus(&self.focus)
            .map(listing_keys)
            .on_action(|_: &Deselect, _, cx| {
                if ui::menu_open(cx) {
                    return;
                }
                // a listing behind the expanded player would take Escape from it
                if crate::chrome::expanded_shown(cx)
                    && !router::trail(cx).read(cx).current().in_settings()
                {
                    Expanded::step_back(cx);
                    cx.stop_propagation();
                    return;
                }
                if let Some(table) = shown_listing(cx) {
                    table.deselect(cx);
                    cx.stop_propagation();
                }
            })
            // Keys wake Immersive's controls wherever the focus is.
            .when(immersive, |this| {
                let stage = self.immersive.clone();
                this.capture_key_down(move |_, _, cx| stage.update(cx, |stage, cx| stage.poke(cx)))
            })
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    // Like the page, the sidebar runs up under a see-through title bar, so the bar
                    // is one frosted surface across the window.
                    .when(!overlay && !immersive, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_none()
                                .mt(-Chrome::top(cx))
                                .when_some(fading_in, |this, shown| this.opacity(shown))
                                .child(sidebar),
                        )
                    })
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .ml(overlay_width)
                            // the page runs up under the see-through title bar
                            .mt(-Chrome::top(cx))
                            .when(overlay, |this| this.overflow_hidden())
                            .when(covered, |this| this.hidden())
                            // A two-finger swipe across the page steps through its history,
                            // as in a browser.
                            .on_scroll({
                                let cue = self.swipe_cue.clone();
                                move |event, window, cx| {
                                    cue.update(cx, |cue, cx| cue.follow(event, window, cx));
                                }
                            })
                            .child(
                                div()
                                    .relative()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_h_0()
                                    .when(hidden > 0. || player, |this| this.overflow_hidden())
                                    // The expanded player takes the whole area and its tint is drawn behind the
                                    // window, so without blur the page under it is left out until it closes.
                                    .when(page, |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .left(-overlay_width)
                                                .right_0()
                                                .top_0()
                                                .bottom_0()
                                                .flex()
                                                .flex_col()
                                                .map(|this| match dissolving {
                                                    true => entering(this, hidden),
                                                    false => veiled(this, hidden),
                                                })
                                                .child(content),
                                        )
                                    })
                                    .when(scrim > 0. && !player, |this| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .left_0()
                                                .right_0()
                                                .top_0()
                                                .bottom_0()
                                                .bg(backdrop)
                                                .opacity(scrim),
                                        )
                                    })
                                    // The header comes last, so it paints over the page and
                                    // the scrim, and spans the same width the page does
                                    // beneath an overlaid sidebar.
                                    .when_some(header.filter(|_| page), |this, header| {
                                        this.child(
                                            div()
                                                .absolute()
                                                .left(-overlay_width)
                                                .right_0()
                                                .top(Chrome::top(cx))
                                                .child(header),
                                        )
                                    })
                                    .when(player || leaving, |this| match immersive {
                                        true => this.child(self.immersive.clone()),
                                        false => this.child(self.expanded.clone()),
                                    }),
                            )
                            .child(self.swipe_cue.clone()),
                    )
                    .when(!paused, |this| this.child(self.sidebar_right.clone()))
                    .when(overlay && !immersive, |this| {
                        this.child(self.sidebar.clone())
                    }),
            )
            .when(!immersive, |this| {
                this.child(
                    div()
                        .relative()
                        .when(underlap, |bar| bar.absolute().left_0().right_0().bottom_0())
                        .child(match fading_in {
                            Some(shown) => div()
                                .h(bar_height)
                                .opacity(shown)
                                .child(self.player_bar.clone())
                                .into_any_element(),
                            None => self
                                .player_bar
                                .clone()
                                .cached(StyleRefinement::default().w_full().h(bar_height))
                                .into_any_element(),
                        }),
                )
            })
            // Entering Immersive, the sidebar and the player bar fade out over the stage.
            .when_some(fading_out, |this, shown| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .bottom_0()
                        .w(sidebar_width)
                        .opacity(shown)
                        .child(self.sidebar.clone()),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .h(bar_height)
                        .opacity(shown)
                        .child(self.player_bar.clone()),
                )
            })
            .children(dialog)
            .child(self.card_menu.clone())
    }
}

/// Answers the keys that walk and act on the page's list, from anywhere in the workspace. GPUI
/// stops an action once something answered it, so with no list in sight each key is passed on,
/// which is how Up and Down reach the volume.
fn listing_keys<E: InteractiveElement>(this: E) -> E {
    this.on_action(|_: &SelectNext, window, cx| match listing_in_sight(cx) {
        Some(table) => table.select_next(window, cx),
        None => cx.propagate(),
    })
    .on_action(
        |_: &SelectPrevious, window, cx| match listing_in_sight(cx) {
            Some(table) => table.select_previous(window, cx),
            None => cx.propagate(),
        },
    )
    .on_action(|_: &Activate, _, cx| match listing_in_sight(cx) {
        Some(table) => table.activate(cx),
        None => cx.propagate(),
    })
    .on_action(|_: &Remove, _, cx| match listing_in_sight(cx) {
        Some(table) => table.remove(cx),
        None => cx.propagate(),
    })
}

/// The page's list, unless the expanded player or the settings dialog covers it.
fn listing_in_sight(cx: &App) -> Option<Box<dyn Listing>> {
    let covered =
        crate::chrome::expanded_shown(cx) || router::trail(cx).read(cx).current().in_settings();
    shown_listing(cx).filter(|_| !covered)
}

/// Gives the open player the focus when nothing holds it, as right after a start, or when the
/// list it covers still does. Its keys are bound in the workspace's context, so without the focus
/// Escape and Space would go nowhere, or to the list.
fn take_keyboard(focus: &FocusHandle, window: &Window, cx: &mut App) {
    if !crate::chrome::expanded_shown(cx) {
        return;
    }
    let listed = shown_listing(cx).is_some_and(|table| table.focused(window, cx));
    if listed || window.focused(cx).is_none() {
        let focus = focus.clone();
        window.defer(cx, move |window, cx| window.focus(&focus, cx));
    }
}

/// The page with its header floated over its top, filling what its column leaves.
fn page_area(page: AnyView, header: Option<AnyView>) -> Div {
    div()
        .relative()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(page)
        .children(header.map(|header| div().absolute().top_0().left_0().right_0().child(header)))
}

/// The dialog's close button, which leaves Settings.
fn close_button() -> ui::Button {
    ui::Button::new("settings-close")
        .ghost()
        .small()
        .icon("icons/x.svg")
        .tooltip("settings-done")
        .on_click(|_, _, cx| router::leave_settings(cx))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use gpui::{AnyElement, Global, TestAppContext};
    use input::VolumeUp;
    use router::Destination;
    use ui::{Cell, ColumnSpec, TableDelegate, TableEvent, TableSource, TableState, Theme};

    use super::*;

    /// A list of three rows with nothing drawn in them.
    struct Rows;

    impl TableSource for Rows {
        type Field = ();

        fn columns(&self) -> &'static [ColumnSpec<()>] {
            &[]
        }

        fn rows(&self, _: &App) -> usize {
            3
        }

        fn cell(&self, _: Cell<()>, _: &mut App) -> AnyElement {
            div().into_any_element()
        }
    }

    /// The part of the workspace that hears the keys, over a page with a list.
    struct Page {
        focus: FocusHandle,
        table: Entity<TableState<Rows>>,
    }

    impl Render for Page {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            take_keyboard(&self.focus, window, cx);
            div()
                .id("workspace")
                .size_full()
                .key_context(crate::shells::shell_context(WORKSPACE_CONTEXT))
                .track_focus(&self.focus)
                .map(listing_keys)
                .child(self.table.clone())
        }
    }

    /// How often the volume went up and the list was asked to remove its picked rows.
    #[derive(Default)]
    struct Heard {
        volume: usize,
        removed: usize,
    }

    impl Global for Heard {}

    #[gpui::test]
    fn the_volume_keys_work_unless_a_list_in_sight_takes_them(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(Theme::dark());
            cx.set_global(Heard::default());
            router::init(Destination::Home, cx);
            let keys = vec!["up".to_owned(), "ctrl-up".to_owned()];
            let chosen = BTreeMap::from([("volume-up".to_owned(), keys)]);
            cx.bind_keys(input::bindings(&chosen, cx));
            cx.on_action(|_: &VolumeUp, cx: &mut App| cx.global_mut::<Heard>().volume += 1);
        });
        let (page, cx) = cx.add_window_view(|window, cx| {
            let table = cx.new(|cx| TableState::new(TableDelegate::new(Rows, px(400.), cx), cx));
            cx.subscribe(&table, |_, _, event, cx| {
                if matches!(event, TableEvent::Removed) {
                    cx.global_mut::<Heard>().removed += 1;
                }
            })
            .detach();
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            Page { focus, table }
        });
        let table = page.read_with(cx, |page, _| page.table.clone());
        let mut seen = Vec::new();
        let mut press = |at: &'static str, key: &str, cx: &mut gpui::VisualTestContext| {
            cx.simulate_keystrokes(key);
            let picked = table.read_with(cx, |table, _| table.delegate().picked());
            let (volume, removed) =
                cx.read_global(|heard: &Heard, _| (heard.volume, heard.removed));
            seen.push((at, volume, removed, picked));
        };

        press("up without a list", "up", cx);
        cx.update(|_, cx| table.claim(cx));
        press("up over a list", "up", cx);
        press("ctrl-up in the list", "ctrl-up", cx);
        cx.update(|_, cx| Expanded::open(cx));
        page.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        press("up in the player", "up", cx);
        press("delete in the player", "delete", cx);
        cx.update(|_, cx| {
            Expanded::close(cx);
            router::navigate(Destination::Equalizer, cx);
        });
        press("up in settings", "up", cx);

        assert_eq!(
            seen,
            [
                ("up without a list", 1, 0, vec![]),
                ("up over a list", 1, 0, vec![2]),
                ("ctrl-up in the list", 2, 0, vec![2]),
                ("up in the player", 3, 0, vec![2]),
                ("delete in the player", 3, 0, vec![2]),
                ("up in settings", 4, 0, vec![2]),
            ]
        );
    }
}
