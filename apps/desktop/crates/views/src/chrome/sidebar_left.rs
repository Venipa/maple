use std::rc::Rc;

use ui::{
    ActiveTheme as _, Button, Card, Deck, DraggedPin, Edge, MenuItem, Panel, Picker, Pin, PinKind,
    Pinnable as _, Popup, Room, SNUG, Scroller, Shield, Side, Spot, Text, Theme, Vacancy, drop_gap,
    drop_into, drop_marker,
};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, DragMoveEvent, Entity, FontWeight, Hsla, MouseButton, MouseDownEvent,
    Pixels, Point, Render, ScrollHandle, SharedString, svg,
};
use gpui::{Window, div, px};
use music::Shape;
use router::{
    Destination, LibraryTab, NavEntry, Navigation, NavigationEvent, SettingsPage, SettingsTab,
    navigate, open_settings,
};
use state::{
    AppSettings, Leaving, Library, Maple, Origin, Outcome, PinSort, Pins, Playback, Shelf, Toast,
    Toasts, holds_once,
};

use crate::screens::settings::{self, SectionSpy, show_section};
use crate::shared::menus::{ItemMenu, item_menu, saved_track};
use crate::shared::nav::{entry_shown, nav_icon, nav_row};
use crate::shared::pins::{leaving, song_of};
use crate::shared::playlist_editor::{Edit, PlaylistEditor};

/// The one drag list the pinned section keeps, so a pin dropped anywhere in it lands in order.
const PINS: &str = "sidebar-pins";

/// The sidebar's navigation rows in order: the entry that can hide each, its icon and where it
/// goes. Library opens on its Playlists tab and On this computer on its Songs tab. Settings lives
/// in the account menu of the title bar and shows here only when added. It opens on the settings
/// page last visited rather than on the one named here.
pub(crate) const NAV: [(NavEntry, &str, Destination); 6] = [
    (NavEntry::Home, "icons/house.svg", Destination::Home),
    (NavEntry::Explore, "icons/compass.svg", Destination::Explore),
    (
        NavEntry::Library,
        "icons/library-big.svg",
        Destination::Library(LibraryTab::Playlists),
    ),
    (
        NavEntry::Local,
        "icons/monitor.svg",
        Destination::Local(LibraryTab::Songs),
    ),
    (
        NavEntry::History,
        "icons/rotate-ccw-clock.svg",
        Destination::History,
    ),
    (
        NavEntry::Settings,
        "icons/settings.svg",
        Destination::Settings(SettingsPage::Account),
    ),
];

const MIN_WIDTH: Pixels = px(160.);
const MAX_WIDTH: Pixels = px(400.);
const HINT_HEIGHT: Pixels = px(42.);
const VACANCY_HEIGHT: Pixels = px(88.);
/// How far the pin mark on a library row falls back from the accent.
const PIN_MARK: f32 = 0.7;
/// The space between two pinned entries, the same as the `gap_1` between the rows above them.
const ROW_GAP: Pixels = px(4.);
/// The rail's side padding in rem, matching the `px_3` both the rail and the full sidebar use.
const RAIL_INSET: f32 = 0.75;
const BORDER: Pixels = px(1.);
/// The size of a row's icon glyph, as `ui::Button` draws it.
const ICON: Pixels = px(16.);
pub(crate) struct SidebarLeft {
    settings: Entity<AppSettings>,
    trail: Entity<Navigation>,
    width: Pixels,
    open: bool,
    /// Whether the listener folded the sidebar down to the rail.
    rail: bool,
    /// Whether the expanded player is open. Over it the sidebar is the rail or nothing, whatever
    /// it is elsewhere, and the toggle switches between the two.
    player: bool,
    /// Whether the listener hid the sidebar over the expanded player.
    player_hidden: bool,
    rail_width: Pixels,
    /// Whether the window leaves too little room for the full width, so only the rail fits.
    narrow: bool,
    cramped: bool,
    forced: Option<bool>,
    /// The width and fold an edge drag started from, which a drag that closes the sidebar
    /// puts back so it reopens the way it was.
    grabbed: Option<(Pixels, bool)>,
    /// Whether an edge drag is held below half the rail, which closes the sidebar on release.
    closing: bool,
    pinned_open: bool,
    dropping: bool,
    drop_gap: Option<usize>,
    /// The playlist a dragged song is held over, which takes the song instead of a new pin.
    drop_into: Option<Pin>,
    playback: Entity<Playback>,
    pins: Entity<Pins>,
    library: Entity<Library>,
    track_menu: ItemMenu,
    context_menu: Option<(Pin, Point<Pixels>)>,
    scrollbar: Entity<ui::Scrollbar>,
    popovers: ui::Popovers,
}

impl SidebarLeft {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = Maple::global(cx).settings.clone();
        let playback = Maple::global(cx).playback.clone();
        let pins = Maple::global(cx).pins.clone();
        let library = Maple::global(cx).library.clone();
        cx.observe(&library, |_, _, cx| cx.notify()).detach();
        cx.observe(&pins, |_, _, cx| cx.notify()).detach();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        let chrome = super::Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let me = cx.entity_id();
        let playlist_scrollbar = cx.new(|_| ui::Scrollbar::inset().watching(me));
        let scrollbar = cx.new(|_| {
            ui::Scrollbar::new(ScrollHandle::new())
                .passive()
                .watching(me)
        });
        let width = sidebar_width(settings.read(cx));
        let open = settings.read(cx).sidebar_open();
        let rail = settings.read(cx).sidebar_rail();
        let pinned_open = settings.read(cx).sidebar_pinned_open();
        let trail = router::trail(cx);

        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<crate::chrome::Expanded>(|this: &mut Self, cx| {
            this.player = crate::chrome::expanded_shown(cx);
            cx.notify();
        })
        .detach();
        let player_hidden = settings.read(cx).player_sidebar_hidden();
        cx.observe(&trail, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<SectionSpy>(|_, cx| cx.notify())
            .detach();
        cx.subscribe(&trail, |this, _, _: &NavigationEvent, cx| {
            this.dismiss(cx);
            cx.notify();
        })
        .detach();

        Self {
            settings,
            trail,
            width,
            open,
            rail,
            player: crate::chrome::expanded_shown(cx),
            player_hidden,
            rail_width: Pixels::ZERO,
            narrow: false,
            forced: None,
            cramped: false,
            grabbed: None,
            closing: false,
            pinned_open,
            dropping: false,
            drop_gap: None,
            drop_into: None,
            playback,
            pins,
            library,
            track_menu: ItemMenu::new(playlist_scrollbar, cx),
            context_menu: None,
            scrollbar,
            popovers: ui::Popovers::default(),
        }
    }

    fn dismiss_menu(&mut self, cx: &mut Context<Self>) {
        self.track_menu.reset(cx);
        self.context_menu = None;
        cx.notify();
    }

    fn menu(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (pin, position) = self.context_menu.clone()?;
        let menu = item_menu(&pin, &self.track_menu, self.playback.clone(), cx);

        Some(
            Popup::new(position, menu)
                .on_close(cx.listener(|this, _, _, cx| this.dismiss_menu(cx))),
        )
    }

    pub fn is_open(&self) -> bool {
        if self.player {
            return !self.player_hidden && !self.cramped;
        }
        self.forced.unwrap_or(self.open && !self.cramped)
    }

    /// Whether the full sidebar stands in the flow as a column, which the title bar continues
    /// to its top edge. Folded to the rail, overlaid or closed it is not.
    pub fn column(&self) -> bool {
        self.is_open() && !self.overlays() && !self.folded() && !self.closing
    }

    pub fn overlays(&self) -> bool {
        self.cramped && self.is_open()
    }

    /// Whether the window has folded a full sidebar onto the rail by itself. An overlaid one
    /// floats over the content, so it keeps the listener's own width.
    fn squeezed(&self) -> bool {
        self.narrow && !self.cramped
    }

    /// Whether the sidebar is drawn as the rail, by choice or because the window is narrow.
    fn folded(&self) -> bool {
        self.player || self.rail || self.squeezed()
    }

    /// Whether the listener closed the sidebar, so only the title bar's toggle or the shortcut
    /// brings it back.
    pub fn closed(&self) -> bool {
        !self.is_open() && !self.closing
    }

    /// Whether the rows are drawn as the rail's icons rather than with their labels.
    fn iconic(&self) -> bool {
        self.folded()
    }

    fn breadth(&self) -> Pixels {
        match (self.closing, self.folded()) {
            (true, _) => Pixels::ZERO,
            (false, true) => self.rail_width,
            (false, false) => self.width,
        }
    }

    pub fn overlay_width(&self) -> Pixels {
        match self.overlays() {
            true => self.breadth(),
            false => Pixels::ZERO,
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !self.overlays() {
            return;
        }
        self.forced = Some(false);
        cx.notify();
    }

    pub fn occupied_width(&self) -> Pixels {
        match self.is_open() && !self.overlays() {
            true => self.breadth(),
            false => Pixels::ZERO,
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.player {
            self.player_hidden = !self.player_hidden;
            let hidden = self.player_hidden;
            self.settings.update(cx, |settings, cx| {
                settings.set_player_sidebar_hidden(hidden, cx)
            });
            cx.notify();
            return;
        }
        match self.cramped {
            true => self.forced = Some(!self.is_open()),
            false => {
                self.open = !self.open;
                self.persist(cx);
            }
        }
        cx.notify();
    }

    fn ceiling(&self, window: &Window, cx: &Context<Self>) -> Pixels {
        let reserved = match self.overlays() {
            true => Pixels::ZERO,
            // Held to the room that keeps it unfolded, so a drag never widens it onto the rail.
            false => SNUG + super::Chrome::reserved_right(cx),
        };

        super::cap(MIN_WIDTH, MAX_WIDTH, reserved, window)
    }

    /// Steps the sidebar down as the window narrows, from the room left once `right` pixels
    /// are held back for the right sidebar: a full sidebar folds onto the rail once it would
    /// leave the content less than `SNUG`, and either one goes cramped when even the rail
    /// leaves less than that. This runs inside a render, where a notify schedules nothing,
    /// so a flip asks for a full window refresh too. That effect lands once the draw is over.
    pub fn adapt(&mut self, right: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.width = ui::snapped(self.width, window);
        self.rail_width = rail_width(window, cx);

        let room = window.viewport_size().width - right;
        let narrow = room - self.width < SNUG;
        let cramped = room - self.rail_width < SNUG;
        if narrow == self.narrow && cramped == self.cramped {
            return;
        }
        if cramped != self.cramped {
            self.forced = None;
        }
        self.narrow = narrow;
        self.cramped = cramped;
        cx.notify();
        cx.refresh_windows();
    }

    /// Follows a drag of the edge. Below half the rail the sidebar shrinks to nothing but keeps
    /// its edge, so the drag can still bring it back, and it closes once the drag lets go.
    /// Otherwise it folds to the rail below halfway between the rail and `MIN_WIDTH` and
    /// unfolds above it, except while the window holds the sidebar on the rail.
    fn resize(&mut self, width: Pixels, cx: &mut Context<Self>) {
        // over the player the rail holds its width
        if self.player {
            return;
        }
        self.grabbed.get_or_insert((self.width, self.rail));
        self.closing = width < self.rail_width / 2.;
        if !self.closing && !self.squeezed() {
            let rail = width < (self.rail_width + MIN_WIDTH) / 2.;
            if !rail {
                self.width = width.max(MIN_WIDTH);
            }
            self.rail = rail;
            self.persist(cx);
        }
        cx.notify();
    }

    /// Ends an edge drag. One let go of below half the rail closes the sidebar with the width
    /// and fold the drag started from, so the toggle reopens it as it was. Runs inside a render,
    /// so it asks for a window refresh for the title bar's toggle to follow.
    fn settle(&mut self, cx: &mut Context<Self>) {
        let grabbed = self.grabbed.take();
        if !std::mem::take(&mut self.closing) {
            return;
        }
        if let Some((width, rail)) = grabbed {
            self.width = width;
            self.rail = rail;
        }
        match self.cramped {
            true => self.forced = Some(false),
            false => self.open = false,
        }
        self.persist(cx);
        cx.refresh_windows();
    }

    /// The navigation entries the listener has not hidden, on the rail and in the full sidebar
    /// alike, with a gap before the pinned section.
    fn navigation(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, (entry, ..)) in NAV.iter().enumerate() {
            if entry_shown(*entry, self.settings.read(cx)) {
                rows.push(self.nav(index, cx));
            }
        }
        if !rows.is_empty() {
            rows.push(self.gap(cx));
        }
        rows
    }

    /// The space between the navigation rows and the pinned section under them.
    fn gap(&self, cx: &App) -> AnyElement {
        div().h(cx.theme().metrics.pad).into_any_element()
    }

    /// The pinned section: its header, and its entries once it is expanded.
    fn pins(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.settings.read(cx).nav_shown(NavEntry::Pins.id()) {
            return Vec::new();
        }

        let header = self.pins_header(cx);
        if !self.pinned_open {
            return vec![header];
        }

        std::iter::once(header)
            .chain(self.pin_entries(window, cx))
            .collect()
    }

    /// The pinned entries, as a `Deck` so only the ones on screen are ever built, or what stands
    /// in for them while there are none.
    fn pin_entries(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let pins = self.pins.read(cx);
        let pinned = pins.entries(cx);
        let rest = match self.settings.read(cx).sidebar_full_library() {
            true => pins.library(cx),
            false => Rc::new(Vec::new()),
        };
        if pinned.is_empty() && rest.is_empty() {
            return (!self.iconic()).then(|| match self.dropping {
                true => hint(cx),
                false => vacancy(),
            });
        }

        let held = pinned.len();
        let count = held + rest.len();
        let row = ui::snapped(cx.theme().metrics.list_row, window);
        Some(
            Deck::new("sidebar-pins-deck")
                .rows((0..count).map(|_| row))
                .gap(ROW_GAP)
                .draw(cx.processor(move |this, index: usize, _, cx| {
                    let pin = match index < held {
                        true => pinned.get(index),
                        false => rest.get(index - held),
                    };
                    match pin {
                        Some(pin) => this.pin_row(index, pin.clone(), held, count, cx),
                        None => div().into_any_element(),
                    }
                }))
                .into_any_element(),
        )
    }

    fn flip_pins(&mut self, cx: &mut Context<Self>) {
        self.pinned_open = !self.pinned_open;
        let open = self.pinned_open;
        self.settings.update(cx, |settings, cx| {
            settings.set_sidebar_pinned_open(open, cx)
        });
        cx.notify();
    }

    fn pins_header(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let open = self.pinned_open;
        let folded = self.iconic();
        let toggle = match folded {
            true => nav_icon(
                "sidebar-pins-toggle",
                "nav-pinned",
                "icons/pin.svg",
                match open {
                    true => theme.foreground,
                    false => theme.muted_foreground,
                },
                theme.sidebar_accent,
            )
            // as small as the full header's toggle, so its pin keeps its place on the rail
            .small()
            .aria_expanded(open)
            .on_click(cx.listener(|this, _, _, cx| this.flip_pins(cx)))
            .into_any_element(),
            false => self.pins_toggle(cx),
        };

        div()
            .id("sidebar-pins-header")
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .w_full()
            .min_w_0()
            .h(theme.metrics.control_small)
            // Narrower on the right than on the left, so the sort glyph sits where a
            // trailing glyph of the rows above would. Folded, the pin stays centred.
            .when(!folded, |header| header.pl_2().pr_1())
            .mt(theme.metrics.pad)
            .mb(px(2.))
            .child(toggle)
            .when(open && !folded, |header| header.child(self.sort_picker(cx)))
            // Dragging over the header aims at the top of the list, which is otherwise
            // out of reach above the first entry.
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedPin>, _, cx| {
                    if !event.bounds.contains(&event.event.position) || this.drop_gap == Some(0) {
                        return;
                    }
                    this.drop_gap = Some(0);
                    this.drop_into = None;
                    cx.notify();
                }),
            )
            .into_any_element()
    }

    fn pins_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let open = self.pinned_open;

        div()
            .id("sidebar-pins-toggle")
            .role(Role::Button)
            .aria_label(i18n::lookup("nav-pinned", None))
            .aria_expanded(open)
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .cursor_pointer()
            .child(
                svg()
                    .path(icons::path(chevron(open)))
                    .flex_none()
                    .size(theme.text(Text::Small))
                    .text_color(theme.muted_foreground),
            )
            .child(
                ui::eyebrow(i18n::lookup("nav-pinned", None), cx)
                    .min_w_0()
                    .truncate(),
            )
            .on_click(cx.listener(|this, _, _, cx| this.flip_pins(cx)))
            .into_any_element()
    }

    fn sort_picker(&self, cx: &App) -> AnyElement {
        let chosen = self.pins.read(cx).sort(cx);
        let reversed = self.pins.read(cx).reversed(cx);
        let full = self.settings.read(cx).sidebar_full_library();
        let arrow = match reversed {
            true => "icons/chevron-down.svg",
            false => "icons/chevron-up.svg",
        };
        let pins = self.pins.clone();

        Picker::icon(
            "sidebar-pins-sort",
            &self.popovers,
            "icons/arrow-up-down.svg",
        )
        .tooltip("tool-sort")
        .sticky()
        .width(Picker::NARROW)
        .tint(match self.pins.read(cx).sorted(cx) {
            true => cx.theme().primary,
            false => cx.theme().muted_foreground,
        })
        .items(PinSort::ALL.into_iter().map(move |sort| {
            let pins = pins.clone();

            MenuItem::new(sort.id(), i18n::lookup(sort.key(), None))
                .selected(Some(sort) == chosen)
                .when(Some(sort) == chosen, |item| item.icon(arrow))
                .on_click(move |_, _, cx| {
                    pins.update(cx, |pins, cx| pins.choose(sort, cx));
                })
        }))
        .item(MenuItem::separator("sidebar-pins-scope"))
        .item(
            MenuItem::new(
                "sidebar-full-library",
                i18n::lookup("nav-show-full-library", None),
            )
            .checked(full)
            .on_click({
                let settings = self.settings.clone();
                move |_, _, cx| {
                    settings.update(cx, |settings, cx| {
                        settings.set_sidebar_full_library(!full, cx)
                    });
                }
            }),
        )
        .into_any_element()
    }

    /// One entry. The first `count` of them are the pins, which carry the drop slots. The rest
    /// is the library underneath, which can be dragged up into the pins but holds no slot.
    fn pin_row(
        &self,
        index: usize,
        pin: Pin,
        count: usize,
        total: usize,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let accent = theme.sidebar_accent;
        let destination = Destination::from(&pin);
        let active = destination == self.trail.read(cx).current();
        let opened = pin.clone();
        let target = pin.clone();
        let aimed = self.drop_into.as_ref() == Some(&pin);
        let held = index < count;
        // Only worth marking when the library sits alongside, since otherwise every row is a pin.
        let marked = held && self.settings.read(cx).sidebar_full_library();
        let edge = match self.drop_gap {
            Some(gap) if held && gap == index => Some(Edge::Above),
            Some(gap) if gap == count && index + 1 == count => Some(Edge::Below),
            _ => None,
        };

        let origin = Origin::from(&pin);
        let playing = self.playback.read(cx).engaged(&origin, cx);
        let warmed = origin.clone();

        let key = format!("{}-{}", pin.kind.key(), pin.id);
        let card = Card::new(SharedString::from(format!("pinned-{key}")), pin.label())
            .aria_description(i18n::lookup(pin.kind.key(), None))
            .cover(pin.cover.clone())
            .fallback(pin.kind.icon())
            .when(pin.kind.round(), Card::circle)
            .when(pin.kind == PinKind::Liked, Card::accent)
            .when(self.iconic(), Card::glance)
            .play(
                playing,
                cx.listener(move |this, _, _, cx| {
                    this.playback
                        .update(cx, |playback, cx| playback.toggle_origin(&origin, cx));
                }),
            )
            .warm({
                let playback = self.playback.clone();
                move |_, cx| playback.update(cx, |playback, cx| playback.warm_origin(&warmed, cx))
            })
            .tint(match active {
                true => theme.foreground,
                false => theme.muted_foreground,
            })
            .meta(caption(pin.kind.key(), marked, cx))
            .lit(active && !aimed, accent)
            .chosen(aimed)
            .press(move |_, _, cx| navigate(destination.clone(), cx))
            .menu(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.track_menu.reset(cx);
                this.context_menu = Some((opened.clone(), event.position));
                cx.notify();
            }))
            .when_else(
                held,
                |card| card.pin_from(pin.clone(), Spot::new(PINS, index)),
                |card| card.pin(pin.clone()),
            )
            .on_drag_move(
                cx.listener(move |this, event: &DragMoveEvent<DraggedPin>, _, cx| {
                    let Some(gap) = drop_gap(event.bounds, event.event.position, index) else {
                        // A fast move can skip the edges, so the row lets go of its aim itself.
                        if this.drop_into.as_ref() == Some(&target) {
                            this.drop_into = None;
                            cx.notify();
                        }
                        return;
                    };
                    let into = (drop_into(event.bounds, event.event.position)
                        && this.accepts(&event.drag(cx).pin, &target, cx))
                    .then(|| target.clone());
                    let gap = match (&into, held) {
                        (Some(_), _) => None,
                        (None, true) => Some(gap),
                        (None, false) => Some(count),
                    };
                    if this.drop_gap != gap || this.drop_into != into {
                        this.drop_gap = gap;
                        this.drop_into = into;
                        cx.notify();
                    }
                }),
            );

        div()
            .id(SharedString::from(format!("pinned-slot-{key}")))
            .role(Role::ListItem)
            .aria_position_in_set(index + 1)
            .aria_size_of_set(total)
            .relative()
            .flex_none()
            .w_full()
            .min_w_0()
            .child(card)
            .when_some(edge, |this, edge| this.child(drop_marker(edge, cx)))
            .into_any_element()
    }

    /// One navigation entry, which navigates and is lit while its page is current.
    fn nav(&self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let accent = theme.sidebar_accent;
        let (entry, icon, destination) = NAV[index].clone();
        let key = entry.key();
        let current = self.trail.read(cx).current();
        let active = destination.same_section(&current);
        let tint = match active {
            true => theme.foreground,
            false => theme.muted_foreground,
        };
        let row = match self.iconic() {
            true => nav_icon(index, key, icon, tint, accent),
            false => on_rail_line(nav_row(index, key, tint, accent).icon(icon), cx),
        };

        row.lit(active, accent)
            .when(active, |button| button.aria_selected(true))
            .on_click(move |_, _, cx| match destination.in_settings() {
                true => open_settings(cx),
                false => navigate(destination.clone(), cx),
            })
            .into_any_element()
    }

    /// Whether `target` takes the dragged `song`: a playlist the listener may edit, and one of
    /// their own for a file, since only this device has it.
    fn accepts(&self, song: &Pin, target: &Pin, cx: &App) -> bool {
        song.kind == PinKind::Song
            && target.kind == PinKind::Playlist
            && self
                .library
                .read(cx)
                .playlist(&target.id)
                .is_some_and(|playlist| {
                    playlist.takes_tracks() && (playlist.owned || !Shelf::of(&song.id).local())
                })
    }

    /// Adds a dropped song to a playlist. When the playlist holds the song already it asks first,
    /// or says so where a second copy cannot go in. Shift held on the drop moves the song instead.
    fn add_into(&self, target: &Pin, song: &Pin, window: &mut Window, cx: &mut Context<Self>) {
        let library = self.library.read(cx);
        let Some(playlist) = library.playlist(&target.id).cloned() else {
            return;
        };
        let track = saved_track(&song.id, cx).unwrap_or_else(|| song_of(song));
        let leaving = window
            .modifiers()
            .shift
            .then(|| self.leaves(song, &playlist.id, cx))
            .flatten();
        let held = library.holds(&playlist.id, &song.id) == Some(true);
        let once = holds_once(&playlist.id, &song.id);
        if held && once && leaving.is_none() {
            Toasts::post(
                Toast::new(Outcome::Info, "toast-track-held").name(playlist.name),
                cx,
            );
            return;
        }
        match held && !once {
            true => PlaylistEditor::open(
                Edit::Again {
                    playlist,
                    track: Box::new(track),
                    leaving,
                },
                window,
                cx,
            ),
            false => self.library.update(cx, |library, cx| match leaving {
                Some(leaving) => library.move_to_playlist(playlist.id, track, leaving, cx),
                None => library.add_to_playlist(playlist.id, track, cx),
            }),
        }
    }

    /// What a moved song leaves. The favorites count only on a `Shape::Saved` shelf, since a
    /// catalog page lists every song.
    fn leaves(&self, song: &Pin, target: &str, cx: &App) -> Option<Leaving> {
        let library = self.library.read(cx);
        match leaving(song.origin.as_deref()?) {
            Leaving::Liked => {
                (library.shape(Shelf::Streaming) == Shape::Saved).then_some(Leaving::Liked)
            }
            Leaving::Playlist(id) => {
                (id != target && library.is_editable(&id)).then_some(Leaving::Playlist(id))
            }
        }
    }

    fn persist(&self, cx: &mut Context<Self>) {
        let width = self.width / px(1.);
        let open = self.open;
        let rail = self.rail;
        self.settings.update(cx, |settings, cx| {
            settings.set_sidebar(width, open, rail, cx)
        });
    }
}

impl Render for SidebarLeft {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let sidebar_bg = theme.sidebar;
        let sidebar_border = theme.sidebar_border;

        self.adapt(super::Chrome::reserved_right(cx), window, cx);

        if !cx.has_active_drag() {
            self.dropping = false;
            self.drop_gap = None;
            self.drop_into = None;
            self.settle(cx);
        }
        let closing = self.closing;

        // Settings open in a dialog with their own groups, so the sidebar keeps the music.
        let mut rows = self.navigation(cx);
        rows.extend(self.pins(window, cx));

        let overlaid = self.overlays();
        // The edge drags past the rail to zero, so a drag can close the sidebar.
        let panel = Panel::new("sidebar-left", Side::Left, self.breadth())
            .limits(Pixels::ZERO, MAX_WIDTH)
            .reach(self.ceiling(window, cx))
            .grip_above(super::Chrome::bottom(cx))
            // Over the expanded player the rail stays as it is, so its edge leaves the
            // scrollbar beside it to the pointer.
            .when(!self.player, |this| {
                this.on_resize(cx.listener(|this, width: &Pixels, _, cx| this.resize(*width, cx)))
            })
            .on_drag_move(cx.listener(|this, _: &DragMoveEvent<DraggedPin>, _, cx| {
                if this.dropping {
                    return;
                }
                this.dropping = true;
                // A drag has nowhere to land while the section is closed, so open it.
                if !this.pinned_open {
                    this.pinned_open = true;
                    this.settings.update(cx, |settings, cx| {
                        settings.set_sidebar_pinned_open(true, cx)
                    });
                }
                cx.notify();
            }))
            .on_drop(cx.listener(|this, dragged: &DraggedPin, window, cx| {
                let gap = this.drop_gap.take();
                this.dropping = false;
                match this.drop_into.take() {
                    Some(playlist) => this.add_into(&playlist, &dragged.pin, window, cx),
                    None => {
                        let pin = dragged.pin.clone().origin(None);
                        this.pins.update(cx, |pins, cx| pins.place(pin, gap, cx));
                    }
                }
                cx.notify();
            }))
            .when(!self.is_open(), |this| this.hidden())
            // Over the expanded player the rail sits bare on the cover's wash, with no edge.
            .map(|this| match self.player {
                true => this.border_color(gpui::transparent_black()),
                false => this
                    .when(!theme.transparent, |this| this.bg(sidebar_bg))
                    .border_color(sidebar_border),
            })
            // A sidebar dragged shut keeps only its edge until the drag lets go.
            .when(closing, |this| this.border_r_0())
            .when(overlaid, |this| {
                this.occlude().absolute().left_0().top_0().bottom_0()
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .when(closing, |this| this.hidden())
                    .child(
                        Scroller::new("sidebar-left-rows", &self.scrollbar)
                            .bottom_inset(super::Chrome::bottom(cx))
                            .top_inset(super::Chrome::top(cx))
                            // Over the expanded player the rail sits on the cover's wash.
                            .when(self.player, |this| {
                                this.haze(super::expanded::wash_top(&self.playback, cx))
                            })
                            .size_full()
                            .child(
                                div()
                                    .id("sidebar-navigation")
                                    .role(Role::Navigation)
                                    .flex()
                                    .flex_col()
                                    .gap_1()
                                    .w_full()
                                    .py_3()
                                    // the rail keeps the full sidebar's inset, so folding it
                                    // only takes the labels away and no icon moves
                                    .px_3()
                                    // Leave the last row somewhere to go, clear of the
                                    // button that floats over the bottom.
                                    .pb(ui::perch_room(cx))
                                    .children(rows),
                            ),
                    )
                    .children(
                        ui::return_top("sidebar-return-top", &self.scrollbar, cx).map(|perch| {
                            match super::Chrome::bottom(cx) > Pixels::ZERO {
                                true => perch
                                    .bottom(super::Chrome::bottom(cx) + theme.metrics.pad * 1.5),
                                false => perch,
                            }
                        }),
                    ),
            )
            .children(self.menu(cx));

        match overlaid {
            false => panel.into_any_element(),
            true => div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .child(
                    Shield::new("sidebar-shield")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _: &MouseDownEvent, _, cx| this.dismiss(cx)),
                        ),
                )
                .child(panel)
                .into_any_element(),
        }
    }
}

/// How wide the left sidebar stands from its saved width, which the settings rail matches.
pub(crate) fn sidebar_width(settings: &AppSettings) -> Pixels {
    px(settings.sidebar_width()).clamp(MIN_WIDTH, MAX_WIDTH)
}

/// One pinned row's width plus the rail's padding and border.
fn rail_width(window: &Window, cx: &App) -> Pixels {
    let row = cx.theme().metrics.list_row;
    ui::snapped(row + window.rem_size() * (RAIL_INSET * 2.) + BORDER, window)
}

/// How the settings dialog lays out for the window's width: the whole rail, a rail of icons, or
/// no rail at all with the sections as a list that opens each page on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SettingsForm {
    /// The dialog of old: named groups down its side.
    Full,
    /// The rail folded to icons, and the dialog filling the window but for a margin.
    Icons,
    /// The window below its title bar, one level at a time: the section list, then a page.
    Narrow,
}

impl SettingsForm {
    /// The form for the window, by the ladder step of its whole width, since the dialog stands
    /// over the sidebars and not in the content area.
    pub(crate) fn of(window: &Window) -> Self {
        match Room::of(window.viewport_size().width) {
            room if room.fits(Room::Vast) => Self::Full,
            room if room.fits(Room::Wide) => Self::Icons,
            _ => Self::Narrow,
        }
    }
}

/// The rail the workspace drew last, so a shortcut can bring its search into view.
struct InstalledRail(Entity<SettingsRail>);

impl gpui::Global for InstalledRail {}

/// The settings groups down the side of the settings dialog, each opening its pages.
pub(crate) struct SettingsRail {
    trail: Entity<Navigation>,
    /// The settings search, drawn above the groups once the root hands it over.
    search: Option<Entity<ui::Input>>,
    /// Scrolls the pages when the dialog is too short for all of them.
    scrollbar: Entity<ui::Scrollbar>,
    /// Whether the narrow dialog shows its section list rather than a page.
    listing: bool,
    /// Whether the icon rail has opened the search field above the page.
    search_open: bool,
}

impl SettingsRail {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let trail = router::trail(cx);
        cx.observe(&trail, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<SectionSpy>(|_, cx| cx.notify())
            .detach();
        let me = cx.entity_id();
        let scrollbar = cx.new(|_| {
            ui::Scrollbar::new(ScrollHandle::new())
                .passive()
                .watching(me)
        });
        cx.set_global(InstalledRail(cx.entity()));
        Self {
            trail,
            search: None,
            scrollbar,
            listing: true,
            search_open: false,
        }
    }

    pub(crate) fn set_search(&mut self, search: Entity<ui::Input>, cx: &mut Context<Self>) {
        self.search = Some(search);
        cx.notify();
    }

    /// Whether the narrow dialog shows its section list, which it does on opening.
    pub(crate) fn listing(&self) -> bool {
        self.listing
    }

    /// Shows the narrow dialog's section list or, for `false`, the page the route names.
    pub(crate) fn set_listing(&mut self, listing: bool, cx: &mut Context<Self>) {
        if self.listing != listing {
            self.listing = listing;
            cx.notify();
        }
    }

    /// Puts the cursor in the settings search, first bringing the field into view: opened above
    /// the page on the icon rail, and the section list on the narrow dialog.
    pub(crate) fn focus_search(window: &mut Window, cx: &mut App) {
        let Some(rail) = cx.try_global::<InstalledRail>().map(|rail| rail.0.clone()) else {
            return;
        };
        let form = SettingsForm::of(window);
        let Some(search) = rail.update(cx, |rail, cx| {
            match form {
                SettingsForm::Full => {}
                SettingsForm::Icons => rail.search_open = true,
                SettingsForm::Narrow => rail.listing = true,
            }
            cx.notify();
            rail.search.clone()
        }) else {
            return;
        };
        window.defer(cx, move |window, cx| {
            search.update(cx, |input, cx| input.focus(window, cx))
        });
    }

    /// Whether the icon rail's search button has opened the field above the page.
    pub(crate) fn search_open(&self) -> bool {
        self.search_open
    }

    /// Closes the search field the icon rail opened, for a dialog that is shutting.
    pub(crate) fn close_search(&mut self, cx: &mut Context<Self>) {
        if self.search_open {
            self.search_open = false;
            cx.notify();
        }
    }

    /// Whether the search holds a query, which the narrow dialog answers with results in place
    /// of its list.
    pub(crate) fn searching(&self, cx: &App) -> bool {
        self.search
            .as_ref()
            .is_some_and(|search| !search.read(cx).text().is_empty())
    }

    /// The width of the rail folded to icons: one pinned row's, as the sidebar's own rail.
    pub(crate) fn icons_width(window: &Window, cx: &App) -> Pixels {
        rail_width(window, cx)
    }

    /// The search field in its labelled landmark, for whichever part of the dialog draws it.
    pub(crate) fn field(&self) -> Option<gpui::Stateful<gpui::Div>> {
        self.search.clone().map(|field| {
            div()
                .id("settings-search")
                .role(Role::Search)
                .aria_label(i18n::lookup("settings-search", None))
                .flex_none()
                .p_3()
                .pb_2()
                .child(field)
        })
    }

    /// Every settings page, under its group's name when the group has more than one, with the
    /// page on show lit as a pill and About Maple at the foot. `Icons` leaves the names off and
    /// sets the groups apart by a line, `Narrow` makes each row a link into its page.
    fn rows(&self, form: SettingsForm, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = *cx.theme();
        let icons = form == SettingsForm::Icons;
        let routed = self.trail.read(cx).current().settings_page();
        // the section scrolled to within the group on show, else the page routed to
        let current = cx
            .try_global::<SectionSpy>()
            .and_then(|spy| spy.in_view)
            .filter(|page| Some(page.tab()) == routed.map(SettingsPage::tab))
            .or(routed);
        let row = |page: SettingsPage| {
            let active = current == Some(page);
            let id = SharedString::from(format!("settings-rail-page-{}", page.id()));
            let button = match form {
                SettingsForm::Icons => nav_icon(
                    id,
                    page.key(),
                    page.icon(),
                    tint(active, &theme),
                    theme.sidebar_accent,
                ),
                SettingsForm::Full => {
                    nav_row(id, page.key(), tint(active, &theme), theme.sidebar_accent)
                        .icon(page.icon())
                }
                SettingsForm::Narrow => {
                    nav_row(id, page.key(), tint(active, &theme), theme.sidebar_accent)
                        .icon(page.icon())
                        .trailing("icons/chevron-right.svg")
                }
            };
            lit(button.rounded_full(), active, &theme).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.listing = false;
                    show_section(page, cx);
                    cx.notify();
                },
            ))
        };
        let divider = || {
            div()
                .flex_none()
                .h(BORDER)
                .mx_2()
                .my_1p5()
                .bg(theme.border)
                .into_any_element()
        };

        let mut rows = Vec::new();
        for tab in SettingsTab::ALL {
            if tab == SettingsTab::About {
                continue;
            }
            let pages = settings::sections(tab);
            if icons && !rows.is_empty() {
                rows.push(divider());
            }
            if let [page] = pages.as_slice() {
                // set off from the group above as far as a caption would be
                rows.push(
                    div()
                        .when(!icons, |row| row.pt_3())
                        .child(row(*page))
                        .into_any_element(),
                );
                continue;
            }
            let count = pages.len();
            rows.push(
                div()
                    .id(SharedString::from(format!("settings-rail-{}", tab.id())))
                    .role(Role::Group)
                    .aria_label(i18n::lookup(tab.key(), None))
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .when(!icons, |group| {
                        group.child(
                            div()
                                .px_3()
                                .pt_3()
                                .pb_1()
                                .text_size(theme.text(ui::Text::Small))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.muted_foreground)
                                .child(i18n::lookup(tab.key(), None)),
                        )
                    })
                    .children(pages.into_iter().enumerate().map(|(index, page)| {
                        row(page)
                            .aria_position_in_set(index + 1)
                            .aria_size_of_set(count)
                    }))
                    .into_any_element(),
            );
        }
        rows.push(div().flex_1().into_any_element());
        if icons {
            rows.push(divider());
        }
        rows.push(row(SettingsPage::About).into_any_element());
        rows
    }

    /// The search button that tops the icon rail: it opens the field above the page and puts the
    /// cursor in it, or closes the field and drops the query.
    fn search_button(&self, cx: &mut Context<Self>) -> Button {
        let theme = *cx.theme();
        let open = self.search_open;
        nav_icon(
            "settings-search-open",
            "settings-search",
            "icons/search.svg",
            tint(open, &theme),
            theme.sidebar_accent,
        )
        .rounded_full()
        .lit(open, theme.sidebar_accent)
        .when(open, |button| button.aria_selected(true))
        .on_click(cx.listener(|this, _, window, cx| {
            this.search_open = !this.search_open;
            let Some(search) = this.search.clone() else {
                return;
            };
            match this.search_open {
                true => window.defer(cx, move |window, cx| {
                    search.update(cx, |input, cx| input.focus(window, cx))
                }),
                false => search.update(cx, |input, cx| input.set_text("", cx)),
            }
            cx.notify();
        }))
    }
}

impl Render for SettingsRail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = SettingsForm::of(window);
        let rows = self.rows(form, cx);
        div()
            .flex()
            .flex_col()
            .size_full()
            .when(form == SettingsForm::Icons, |rail| {
                rail.child(div().flex_none().p_2().child(self.search_button(cx)))
            })
            .when(form == SettingsForm::Full, |rail| {
                rail.children(self.field())
            })
            .child(
                div().relative().flex_1().min_h_0().child(
                    Scroller::new("settings-rail-rows", &self.scrollbar)
                        .size_full()
                        .child(
                            div()
                                .id("settings-rail")
                                .role(Role::Navigation)
                                .aria_label(i18n::lookup("nav-settings", None))
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .min_h_full()
                                .when(form == SettingsForm::Icons, |rail| rail.px_2())
                                .when(form != SettingsForm::Icons, |rail| rail.px_3())
                                .pb_3()
                                .children(rows),
                        ),
                ),
            )
    }
}

/// Puts a full row's icon on the line through the covers' centres, where the rail centres its
/// icons, so folding to the rail and back takes the labels away and moves no icon.
fn on_rail_line(row: Button, cx: &App) -> Button {
    row.pl((cx.theme().metrics.list_row - ICON) / 2.)
}

/// The kind of an entry, behind a dimmed pin when it is one of the pinned ones.
fn caption(kind: &'static str, marked: bool, cx: &App) -> impl IntoElement {
    let theme = *cx.theme();

    div()
        .flex()
        .items_center()
        .gap(theme.metrics.pad / 4.)
        .min_w_0()
        .when(marked, |row| {
            row.child(
                svg()
                    .path(icons::path("icons/pin.svg"))
                    .flex_none()
                    .size(theme.text(Text::Tiny))
                    .text_color(theme.primary.opacity(PIN_MARK)),
            )
        })
        .child(div().min_w_0().truncate().child(i18n::lookup(kind, None)))
}

fn hint(cx: &App) -> AnyElement {
    let theme = *cx.theme();

    div()
        .flex()
        .flex_none()
        .min_w_0()
        .items_center()
        .justify_center()
        // A narrow sidebar wraps the line, so the box grows rather than the text spilling out.
        .min_h(HINT_HEIGHT)
        .mx_2()
        .px_2()
        .py_1()
        .rounded(theme.radius)
        .border_1()
        .border_dashed()
        .border_color(theme.sidebar_border)
        .text_size(theme.text(Text::Small))
        .text_color(theme.muted_foreground)
        .text_center()
        .child(ui::spoken("sidebar-pin-hint", i18n::lookup("nav-pin-hint", None)).min_w_0())
        .into_any_element()
}

fn vacancy() -> AnyElement {
    Vacancy::new(i18n::lookup("nav-nothing-pinned", None))
        .spoken("sidebar-nothing-pinned")
        .icon("icons/pin.svg")
        .compact()
        .flex_none()
        .h(VACANCY_HEIGHT)
        .px_2()
        .into_any_element()
}

/// The label colour of a settings row, brighter on the current one.
fn tint(active: bool, theme: &Theme) -> Hsla {
    match active {
        true => theme.foreground,
        false => theme.muted_foreground,
    }
}

/// Lights a settings row while it is the current one: the sidebar accent behind a semi-bold label.
fn lit(row: Button, active: bool, theme: &Theme) -> Button {
    row.lit(active, theme.sidebar_accent).when(active, |row| {
        row.aria_selected(true).font_weight(FontWeight::SEMIBOLD)
    })
}

fn chevron(open: bool) -> &'static str {
    match open {
        true => "icons/chevron-down.svg",
        false => "icons/chevron-right.svg",
    }
}
