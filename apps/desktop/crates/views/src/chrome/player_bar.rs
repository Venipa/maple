mod ytm;

use router::{Destination, Link, navigate};
use ui::ActiveTheme as _;
use ui::Tails as _;
use ui::Tipped as _;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, Render, SharedString, StyledText,
};
use gpui::{Window, div, px};
use i18n::t;
use input::{ShowMembers, ToggleImmersive, ToggleLyrics, ToggleQueue};
use state::{
    AppSettings, Maple, Playback, PlayerBarLayout, PlayerStyle, Queue, SideTab, YouTubeBarLayout,
};
use ui::{
    Artwork, Badge, Button, InlineLink, InlineLinks, Perch, Pinnable, Popup, Room, Scrollbar,
    Scrubber, ScrubberState,
};

use crate::chrome::sessions_button::SessionsButton;
use crate::chrome::timeline::{Part, Timeline};
use crate::chrome::{Chrome, Expanded, SidebarRight};
use crate::shared::menus::ItemMenu;
use crate::shared::pins::Pinned as _;
use crate::shared::transport::{like, moved, percent, transport, volume_icon};
use crate::shared::volume::{RisingVolume, VolumeHost, rising_volume, turn_volume};
use ytm::{guard, guarded, is_youtube};

/// How dark the YouTube Music cover goes under the pointer, and how long that takes.
const COVER_SCRIM: f32 = 0.45;
const COVER_FADE: std::time::Duration = std::time::Duration::from_millis(140);
/// The size of the Immersive icon on the cover.
const COVER_ICON: Pixels = px(20.);

const SEEK_MAX: f32 = 560.;
const VOLUME_WIDTH: f32 = 110.;
/// The least a volume slider that gives way to the seek bar shrinks to.
const VOLUME_TIGHT: f32 = 72.;
/// How wide a small icon button draws: `SMALL_INSET` on each side of a 16 px icon. Every button
/// on the classic bar's right side is one, the sessions picker included.
const ICON_BUTTON: f32 = 32.;
/// The classic bar's spacing in rems: its `px_5` at either end, its `gap_4` between the three
/// columns, the right side's `gap_2` between its groups, the `gap_1` between the panel buttons
/// and the volume group's `gap_1` between the mute button and the slider.
const BAR_PAD: f32 = 1.25;
const COLUMN_GAP: f32 = 1.;
const SIDE_GAP: f32 = 0.5;
const TOOL_GAP: f32 = 0.25;
const VOLUME_GAP: f32 = 0.25;
/// The width the classic bar's middle column holds while the volume slider gives way beside
/// it, the least it shrinks to before the volume folds into a button, and the least it takes
/// once the volume has folded, about the transport's own width over a short seek bar.
const SEEK_KEEP: f32 = 300.;
const SEEK_LEAST: f32 = 260.;
const SEEK_FLOOR: f32 = 220.;
/// The room a side of the classic bar keeps for the track's title once the volume has folded,
/// as a share of the cover metric.
const TITLE_ROOM: f32 = 1.4;
/// The stacked bar's `gap_2` between its two rows, in rems.
const STACK_GAP: f32 = 0.5;

/// How the bar draws its volume control.
#[derive(Clone, Copy)]
enum Volume {
    /// The mute button with a slider this wide beside it.
    Slider(Pixels),
    /// The mute button alone, with a slider that rises over it on hover.
    Rising,
}

pub(crate) struct PlayerBar {
    playback: Entity<Playback>,
    settings: Entity<AppSettings>,
    track_menu: ItemMenu,
    sessions: Entity<SessionsButton>,
    context_menu: Option<(music::Track, Point<Pixels>)>,
    /// Where the YouTube Music bar's ⋯ menu opened, while it is open.
    more: Option<Point<Pixels>>,
    /// The clocks and the seek bar, which follow the position without redrawing the bar.
    timeline: Entity<Timeline>,
    /// The YouTube Music bar's seek line and its "elapsed / total" clock.
    edge: Entity<Timeline>,
    clock: Entity<Timeline>,
    volume: ScrubberState,
    /// The mute memory and the drag both volume controls share, and the slider that rises
    /// over the button where the bar has no room for one beside it.
    rising: RisingVolume,
    over_volume: Option<f32>,
}

impl VolumeHost for PlayerBar {
    fn volume(&mut self) -> &mut RisingVolume {
        &mut self.rising
    }

    fn playback(&self) -> &Entity<Playback> {
        &self.playback
    }
}

impl PlayerBar {
    pub fn new(playback: Entity<Playback>, queue: Entity<Queue>, cx: &mut Context<Self>) -> Self {
        let library = Maple::global(cx).library.clone();
        let settings = Maple::global(cx).settings.clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&queue, |_, _, cx| cx.notify()).detach();
        cx.observe(&library, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Expanded>(|_, cx| cx.notify()).detach();

        let me = cx.entity_id();
        let playlist_scrollbar = cx.new(|_| Scrollbar::inset().watching(me));
        let sessions = cx.new(SessionsButton::new);
        let timeline = cx.new(|cx| Timeline::new(playback.clone(), Part::Full, cx));
        let edge = cx.new(|cx| Timeline::new(playback.clone(), Part::Line, cx));
        let clock = cx.new(|cx| Timeline::new(playback.clone(), Part::Clock, cx));

        Self {
            playback,
            settings,
            track_menu: ItemMenu::new(playlist_scrollbar, cx),
            sessions,
            context_menu: None,
            more: None,
            timeline,
            edge,
            clock,
            volume: ScrubberState::new("volume"),
            over_volume: None,
            rising: RisingVolume::new("volume-rise"),
        }
    }

    /// The width the bar lays itself out for: the window's, in a preview too.
    fn span_width(&self, window: &Window) -> Pixels {
        window.viewport_size().width
    }

    fn open_context_menu(
        &mut self,
        track: music::Track,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.track_menu.reset(cx);
        self.context_menu = Some((track, position));
        cx.notify();
    }

    /// Adds the checkable "Quiet player" item under the track menu, which is how the listener
    /// switches between the YouTube Music player and Quiet from the bar.
    fn quiet_item(&self, menu: ui::Menu, cx: &gpui::App) -> ui::Menu {
        let quiet = self.settings.read(cx).player_style() == PlayerStyle::Quiet;
        menu.item(ui::MenuItem::separator("player-style-separator"))
            .item(
                ui::MenuItem::new("player-quiet", t!("player-quiet"))
                    .checked(quiet)
                    .on_click(move |_, _, cx| {
                        let style = match quiet {
                            true => PlayerStyle::YouTubeMusic,
                            false => PlayerStyle::Quiet,
                        };
                        Expanded::close(cx);
                        Maple::global(cx)
                            .settings
                            .clone()
                            .update(cx, |settings, cx| settings.set_player_style(style, cx));
                    }),
            )
    }

    /// Opens the track menu on whatever is playing when the click lands, so a render does not
    /// have to hold a copy of the track for a menu that is rarely asked for.
    fn open_playing_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(track) = self.playback.read(cx).shown_track(cx) else {
            return;
        };
        self.open_context_menu(track, position, cx);
    }

    fn hover(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let pad = cx.theme().metrics.pad;
        self.timeline
            .update(cx, |timeline, cx| timeline.hover(event.position, cx));
        self.edge
            .update(cx, |timeline, cx| timeline.hover(event.position, cx));
        let volume = self.volume.hovered(event.position, pad);

        if moved(self.over_volume, volume) {
            self.over_volume = volume;
            cx.notify();
        }
    }

    /// The volume control, drawn the way `volume` says.
    fn sound(&self, volume: Volume, cx: &mut Context<Self>) -> AnyElement {
        match volume {
            Volume::Slider(width) => self.slider(width, cx).into_any_element(),
            Volume::Rising => {
                rising_volume(&self.rising, &self.playback, false, cx).into_any_element()
            }
        }
    }

    /// The mute button with a volume slider `width` wide beside it.
    fn slider(&self, width: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let empty = theme.muted_foreground.opacity(0.3);
        let level = self.playback.read(cx).shown_volume(cx);
        let muted = self.playback.read(cx).muted(cx);
        let showing = self.over_volume.is_some() || self.rising.held;
        let bubble = showing.then(|| (level, percent(level)));

        div()
            .id("player-volume")
            .role(Role::Group)
            .aria_label(t!("equalizer-status-volume"))
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .on_scroll(cx.listener(turn_volume))
            .child(
                Button::new("volume")
                    .ghost()
                    .small()
                    .rounded_full()
                    .size(theme.metrics.control)
                    .icon(volume_icon(level))
                    .tooltip_above(match muted {
                        true => "player-unmute",
                        false => "player-mute",
                    })
                    .tint(theme.muted_foreground)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.playback
                            .update(cx, |playback, cx| playback.toggle_muted(cx));
                    })),
            )
            .child(
                div().w(width).flex_none().child(
                    Scrubber::new(&self.volume, level)
                        .name(t!("equalizer-status-volume"))
                        .value(percent(level))
                        .colors(theme.progress_bar, empty, theme.progress_bar)
                        .when_some(bubble, |this, (at, text)| this.bubble(at, text))
                        .on_move(cx.listener(|this, fraction: &f32, _, cx| {
                            let level = *fraction;
                            this.rising.held = true;
                            this.playback
                                .update(cx, |playback, _| playback.slide_volume(level));
                            cx.notify();
                        }))
                        .on_release(cx.listener(|this, _: &MouseUpEvent, _, cx| {
                            this.rising.held = false;
                            this.playback
                                .update(cx, |playback, cx| playback.end_volume_slide(cx));
                            cx.notify();
                        })),
                ),
            )
    }

    fn side_buttons(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let (open, tab, lyrics) = {
            let settings = self.settings.read(cx);
            (
                settings.sidebar_right_open(),
                settings.sidebar_right_tab(),
                settings.lyrics_enabled(),
            )
        };

        let button = move |id: &'static str, icon: &'static str, hint: &'static str, side| {
            let showing = open && tab == side;

            Button::new(id)
                .ghost()
                .small()
                .rounded_full()
                .size(theme.metrics.control)
                .icon(icon)
                .tooltip_above(hint)
                .selected(showing)
                .tint(match showing {
                    true => theme.foreground,
                    false => theme.muted_foreground,
                })
                .on_click(move |_, window, cx| {
                    let action: Box<dyn gpui::Action> = match side {
                        SideTab::Queue => Box::new(ToggleQueue),
                        SideTab::Lyrics => Box::new(ToggleLyrics),
                        SideTab::Members => Box::new(ShowMembers),
                    };
                    window.dispatch_action(action, cx);
                })
        };

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when(lyrics, |this| {
                this.child(button(
                    "player-lyrics",
                    "icons/mic-vocal.svg",
                    "lyrics-title",
                    SideTab::Lyrics,
                ))
            })
            .child(button(
                "player-queue",
                "icons/list-music.svg",
                "queue-title",
                SideTab::Queue,
            ))
            .into_any_element()
    }

    /// The button that enters Immersive, opening the expanded player first, as a circle
    /// `diameter` across. Immersive's leave button stands in the same spot.
    pub(super) fn immersive_button(&self, diameter: Pixels) -> Button {
        Button::new("toggle-immersive")
            .ghost()
            .small()
            .rounded_full()
            .size(diameter)
            .icon("icons/maximize.svg")
            .tooltip_above("player-immersive")
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleImmersive), cx))
    }

    fn now_playing(
        &self,
        room: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let label = match self.playback.read(cx).shown_track(cx) {
            Some(track) => SharedString::from(format!("{} — {}", track.name, track.artists)),
            None => t!("player-nothing-playing"),
        };
        div()
            .id("now-playing")
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .items_center()
            .gap_3()
            .flex_1()
            .min_w_0()
            .child(self.artwork(window, cx))
            .when(room, |this| {
                this.child(guard(self.track_details(false, false, cx)))
            })
    }

    /// The playing cover keeps its album link and context menu in every layout.
    fn artwork(&self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let layout = self.settings.read(cx).player_bar_layout();
        let artwork = ui::snapped(
            match !is_youtube(cx)
                && layout == PlayerBarLayout::Compact
                && !Self::stacked(Room::of(self.span_width(window)), layout)
            {
                true => theme.metrics.thumb,
                false => theme.metrics.row,
            },
            window,
        );
        let shown = self.playback.read(cx).shown_track(cx);
        let track = shown.as_ref();
        let cover = track.and_then(|track| track.cover.clone());
        let album = track.map(|track| match track.album.is_empty() {
            true => t!("song-view-album"),
            false => SharedString::from(track.album.clone()),
        });
        let youtube = is_youtube(cx);
        let theme = *cx.theme();
        let fade = window.use_keyed_state("now-playing-cover-hover", cx, |_, _| {
            ui::HoverFade::new(COVER_FADE)
        });
        let lit = fade.update(cx, |fade, cx| fade.level(window, cx));
        div()
            .id("now-playing-artwork")
            .relative()
            .when_some(track.and_then(|track| track.pin()), Pinnable::pin)
            .map(|this| match youtube {
                // The YouTube Music cover enters Immersive; the title keeps the album link.
                true => this
                    .role(Role::Button)
                    .aria_label(t!("player-immersive"))
                    .cursor_pointer()
                    .tip("player-immersive", Perch::Above)
                    .on_hover(move |hovered, _, cx| fade.update(cx, |fade, _| fade.set(*hovered)))
                    .on_click(|_, window, cx| {
                        cx.stop_propagation();
                        window.dispatch_action(Box::new(ToggleImmersive), cx)
                    }),
                false => this
                    .when_some(
                        track.and_then(|track| track.album_id.clone()),
                        |this, album| this.link(Destination::Album(album.into())),
                    )
                    .when_some(album, |this, album| this.aria_label(album)),
            })
            .when(track.is_some(), |this| {
                this.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.open_playing_menu(event.position, cx);
                    }),
                )
            })
            .child(Artwork::new(cover).size(artwork))
            .when(youtube, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(Artwork::rounding(cx))
                        .bg(gpui::black().opacity(COVER_SCRIM * lit))
                        .child(
                            gpui::svg()
                                .path(icons::path("icons/maximize.svg"))
                                .size(COVER_ICON)
                                .text_color(theme.overlay_foreground.opacity(lit)),
                        ),
                )
            })
            .flex_none()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// Track and artist links, explicit badge and favorite action, optionally centered without
    /// moving the cover or transport with them. The YouTube Music bar passes `ytm`: it keeps the
    /// favorite for its thumbs and names the album after the artists.
    fn track_details(&self, centered: bool, ytm: bool, cx: &mut Context<Self>) -> gpui::Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let artists = theme.text(ui::Text::Small);
        let shown = self.playback.read(cx).shown_track(cx);
        let track = shown.as_ref();
        let explicit = track.is_some_and(|track| track.explicit);
        let title = match track {
            Some(track) => {
                let name = SharedString::from(track.name.clone());
                let text = StyledText::new(name.clone());
                let layout = text.layout().clone();
                div()
                    .id("now-playing-track")
                    .when_some(track.pin(), Pinnable::pin)
                    .map(|this| match track.album_id.clone() {
                        Some(album_id) => this
                            .aria_label(name.clone())
                            .hover(|style| style.underline())
                            .link(Destination::Album(album_id.into())),
                        None => this.role(Role::Label).aria_value(name.clone()),
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            window.prevent_default();
                            this.open_playing_menu(event.position, cx);
                        }),
                    )
                    .child(text)
                    .tip_clipped(name, layout, Perch::Above)
                    .min_w_0()
                    .truncate()
                    .tails()
            }
            None => div()
                .id("now-playing-album")
                .role(Role::Status)
                .aria_label(t!("player-nothing-playing"))
                .child(t!("player-nothing-playing"))
                .min_w_0()
                .text_color(muted)
                .truncate(),
        };
        let actions = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when(explicit, |this| {
                this.child(div().flex_none().child(Badge::explicit()))
            })
            .when(!ytm, |this| this.child(like(track, &self.playback, cx)));
        let headline = match centered {
            true => {
                // Equal clearance on both sides keeps the title itself centered. Actions sit
                // outside its measured width and remain reachable even for a truncated title.
                let clearance = theme.metrics.control_small
                    * match explicit {
                        true => 2.,
                        false => 1.,
                    }
                    + theme.metrics.pad;
                div().w_full().flex().justify_center().px(clearance).child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .min_w_0()
                        .min_h(theme.text(ui::Text::Body) * ui::LEADING)
                        .child(title)
                        .child(
                            actions
                                .absolute()
                                .left(gpui::relative(1.))
                                .ml(theme.metrics.pad * 0.5)
                                .top_0()
                                .bottom_0(),
                        ),
                )
            }
            // The row is one line of the title tall, so the heart beside it reaches past it rather
            // than pushing the artist line down.
            false => div()
                .w_full()
                .flex()
                .min_w_0()
                .items_center()
                .h(theme.text(ui::Text::Body) * ui::LEADING)
                .gap_1()
                .child(title)
                .child(actions),
        };
        div()
            .flex()
            .flex_col()
            .line_height(gpui::relative(ui::LEADING))
            .gap(theme.metrics.pad / 2.)
            .when(centered, |this| this.items_center())
            .justify_center()
            .flex_1()
            .min_w_0()
            .child(headline)
            .when_some(track, |this, track| {
                let links = InlineLinks::new(
                    "now-playing-artist",
                    track.artist_refs.iter().map(|artist| {
                        InlineLink::new(artist.name.clone(), artist.id.clone().map(Into::into))
                    }),
                    track.artists.clone(),
                    muted,
                )
                .text_size(artists)
                .when(centered, |this| this.justify_center())
                .truncate()
                .on_click(|id, cx| {
                    navigate(Destination::Artist(id), cx);
                });
                match ytm {
                    false => this.child(links),
                    true => this.child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .min_w_0()
                            .child(links)
                            .when(!track.album.is_empty(), |this| {
                                this.child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(artists)
                                        .text_color(muted)
                                        .child(SharedString::from(format!("• {}", track.album))),
                                )
                            }),
                    ),
                }
            })
    }
}

impl PlayerBar {
    /// Splits the classic bar's row: how wide the seek bar's column in the middle is, and how
    /// the volume draws. The two sides always share what is left evenly, so the middle stays
    /// centred. While the middle has `SEEK_KEEP` the row splits in even thirds. Narrower, the
    /// volume slider gives way first, down to `VOLUME_TIGHT`, then the middle, down to
    /// `SEEK_LEAST`, and only then does the volume fold into a button whose slider rises on
    /// hover. From there the middle gives the track's title `TITLE_ROOM`, down to
    /// `SEEK_FLOOR`. `tools` counts the icon buttons before the volume.
    fn classic(width: Pixels, window: &Window, tools: usize, cx: &gpui::App) -> (Pixels, Volume) {
        let title = cx.theme().metrics.cover * TITLE_ROOM;
        let rem = window.rem_size();
        let button = px(ICON_BUTTON);
        let row = width - rem * (BAR_PAD + COLUMN_GAP) * 2.;
        let tools = button * tools as f32 + rem * TOOL_GAP * tools.saturating_sub(1) as f32;
        // The right side without its slider: the buttons, the mute and Immersive buttons and
        // the gaps between them.
        let rising = tools + button * 2. + rem * SIDE_GAP * 2.;
        let around = rising + rem * VOLUME_GAP;
        let keep = (row / 3.).max(px(SEEK_KEEP)).min(px(SEEK_MAX));
        let slider = (row - keep) / 2. - around;
        if slider >= px(VOLUME_TIGHT) {
            return (keep, Volume::Slider(slider.min(px(VOLUME_WIDTH))));
        }
        let middle = row - (around + px(VOLUME_TIGHT)) * 2.;
        if middle >= px(SEEK_LEAST) {
            return (middle, Volume::Slider(px(VOLUME_TIGHT)));
        }
        let middle = (row - title * 2.)
            .max(px(SEEK_FLOOR))
            .min(keep)
            .min(row - rising * 2.);
        (middle, Volume::Rising)
    }

    /// The volume slider keeps its full width until the window is as narrow as the one that
    /// stacks the classic bar, so a layout that stacks sooner still matches it.
    fn volume_width(room: Room) -> Pixels {
        match room.fits(Room::Roomy) {
            true => px(VOLUME_WIDTH),
            false => px(VOLUME_TIGHT),
        }
    }

    /// Centered needs room for its three columns; smaller windows keep every control reachable
    /// in the shared responsive layout. Only the width the bar is laid out for determines the choice.
    fn stacked(span: Room, layout: PlayerBarLayout) -> bool {
        let room = match layout {
            PlayerBarLayout::Centered => Room::Wide,
            _ => Room::Roomy,
        };
        !span.fits(room)
    }

    /// How far below its place in a full-height bar the Immersive button sits, which is where
    /// a stacked or compact bar puts it. Immersive drops its own corner by as much, so the
    /// button stays under the pointer as Immersive comes and goes.
    pub(crate) fn immersive_drop(window: &Window, cx: &gpui::App) -> Pixels {
        let theme = *cx.theme();
        let layout = Maple::global(cx).settings.read(cx).player_bar_layout();
        let spare = theme.metrics.player_bar - Self::height(window, cx);
        let drop = match Self::stacked(Chrome::window_room(window), layout) {
            // The button's row is centred under the cover's row and the gap between the two.
            true => spare + theme.metrics.row + window.rem_size() * STACK_GAP,
            false => spare,
        };
        ui::snapped((drop / 2.).max(Pixels::ZERO), window)
    }

    /// The height the workspace reserves, shared by the overlay's bottom scroll clearance.
    pub(crate) fn height(window: &Window, cx: &gpui::App) -> Pixels {
        Self::height_in(Chrome::window_room(window), window, cx)
    }

    /// The height of a bar laid out for `span`.
    pub(crate) fn height_in(span: Room, window: &Window, cx: &gpui::App) -> Pixels {
        let theme = *cx.theme();
        if is_youtube(cx) {
            // the floating bar keeps its own height and reserves the gap under it too
            let gap = match ytm::youtube_layout(cx) {
                YouTubeBarLayout::Floating => ytm::ISLAND_INSET,
                _ => Pixels::ZERO,
            };
            return ui::snapped(theme.metrics.player_bar + gap, window);
        }
        let layout = Maple::global(cx).settings.read(cx).player_bar_layout();
        let height = match (Self::stacked(span, layout), layout) {
            (true, _) => theme.metrics.player_bar + theme.metrics.pad * 3.,
            (false, PlayerBarLayout::Compact) => theme.metrics.row + theme.metrics.pad * 2.,
            _ => theme.metrics.player_bar,
        };
        ui::snapped(height, window)
    }
}

impl Render for PlayerBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let width = self.span_width(window);
        let span = Room::of(width);
        let layout = self.settings.read(cx).player_bar_layout();
        let stacked = !is_youtube(cx) && Self::stacked(span, layout);
        let transparent = self.settings.read(cx).player_bar_translucent();
        let height = Self::height_in(span, window, cx);
        // Equal wings keep the title centered while reserving the original volume slider width.
        let centered_wing = theme.metrics.control * 4. + px(VOLUME_WIDTH) + theme.metrics.pad * 3.;
        let show_track = span.fits(Room::Snug);
        let sides = match SidebarRight::available_in(width) {
            true => Some(self.side_buttons(cx)),
            false => None,
        };
        // the Sessions button stands with the panel buttons, one gap apart like them, and takes no
        // gap of its own while it draws nothing or the listener hid it
        let picker = self.settings.read(cx).sessions_button()
            && Maple::global(cx).listening.read(cx).available(cx);
        let tools = usize::from(picker)
            + match sides.is_some() {
                true => 1 + usize::from(self.settings.read(cx).lyrics_enabled()),
                false => 0,
            };
        let buttons = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when(picker, |this| this.child(self.sessions.clone()))
            .children(sides);

        let seek = self.timeline.clone();

        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(self.settings.read(cx), cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<Pixels> = None;
        let shape = match is_youtube(cx) {
            true => Shape::of(ytm::youtube_layout(cx)),
            false => Shape::Band,
        };
        let radius = match shape {
            Shape::Band => radius,
            _ => None,
        };
        let height = match shape {
            Shape::Island => height - ytm::ISLAND_INSET,
            _ => height,
        };

        let base = div()
            .id("player-bar")
            .role(Role::Toolbar)
            .aria_label(t!("settings-page-player-bar"))
            .flex()
            .w_full()
            .h(height)
            .flex_none()
            .px_5()
            .when(stacked, |this| this.py_2())
            .when_some(radius, |this, radius| this.rounded_b(radius))
            .map(
                |this| match (crate::chrome::expanded_shown(cx), transparent) {
                    (true, _) => ui::backdrop_glass(this, cx),
                    (false, true) => ui::bar_surface(this, cx).text_color(theme.popover_foreground),
                    // the raised sheet and the floating bar stand one tone above the page
                    (false, false) if shape != Shape::Band => this.bg(theme.popover).shadow_lg(),
                    (false, false) => {
                        this.when(!theme.transparent, |this| this.bg(theme.secondary))
                    }
                },
            )
            .map(|this| shape.round(this))
            // a dark layer under the glass keeps the bar readable over a bright cover or page
            .when(crate::chrome::expanded_shown(cx) || transparent, |this| {
                this.relative().child(
                    div()
                        .absolute()
                        .inset_0()
                        .when_some(radius, |this, radius| this.rounded_b(radius))
                        .map(|this| shape.round(this))
                        .map(|this| match crate::chrome::expanded_shown(cx) {
                            true => this.bg(theme.overlay.opacity(super::SHADE)),
                            false => this.bg(theme.overlay.alpha(super::PAGE_SHADE)),
                        }),
                )
            })
            .border_t_1()
            .border_color(match is_youtube(cx) {
                // The YouTube Music bar's seek line is its top edge, so it has no border there.
                true => gpui::transparent_black(),
                false => theme.border,
            })
            .occlude()
            // Quiet bars open the expanded player from a bare part of the bar, as the YouTube Music bar does.
            .when(!is_youtube(cx), |this| {
                this.on_click(|_, _, cx| Expanded::toggle(cx))
            })
            .on_mouse_move(cx.listener(Self::hover))
            .on_hover(cx.listener(|this, over: &bool, _, cx| {
                if !*over {
                    this.timeline.update(cx, |timeline, cx| timeline.leave(cx));
                    this.edge.update(cx, |timeline, cx| timeline.leave(cx));
                }
            }));

        let context_menu = self.context_menu.clone().map(|(track, position)| {
            Popup::new(
                position,
                self.quiet_item(self.track_menu.for_track(&track, cx), cx),
            )
            .on_close(cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
        });

        let youtube = is_youtube(cx);
        let content = match (youtube, stacked, layout) {
            (true, ..) => self.youtube_bar(base, window, cx),
            (false, true, _) => base
                .flex_col()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(self.now_playing(show_track, window, cx))
                        .child(guarded(transport(&self.playback, false, cx))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(guard(div().flex_1().min_w_0()).child(seek))
                        .child(guarded(buttons))
                        .child(guarded(
                            self.sound(Volume::Slider(Self::volume_width(span)), cx),
                        ))
                        .child(guarded(self.immersive_button(theme.metrics.control))),
                ),
            (false, false, PlayerBarLayout::Centered) => base
                .items_center()
                .py(theme.metrics.pad)
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(self.artwork(window, cx))
                        .child(guarded(transport(&self.playback, false, cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(SEEK_MAX))
                        .h_full()
                        .flex()
                        .flex_col()
                        .justify_center()
                        .child(guard(self.track_details(true, false, cx).w_full()))
                        .child(guard(div().flex_none().w_full()).child(seek)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(guarded(buttons))
                        .child(guarded(self.sound(Volume::Slider(px(VOLUME_WIDTH)), cx)))
                        .child(guarded(self.immersive_button(theme.metrics.control))),
                ),
            (false, false, PlayerBarLayout::Compact) => base
                .items_center()
                .gap_3()
                .child(
                    self.now_playing(show_track, window, cx)
                        .max_w(theme.metrics.cover * 1.6),
                )
                .child(guarded(transport(&self.playback, false, cx)))
                .child(guard(div().flex_1().min_w_0()).child(seek))
                .child(guarded(buttons))
                .child(guarded(self.sound(Volume::Slider(px(VOLUME_WIDTH)), cx)))
                .child(guarded(self.immersive_button(theme.metrics.control))),
            // The two sides share what the middle leaves them evenly, so the transport and the
            // seek bar stay centred. `classic` works out how wide the middle is and how the
            // volume draws.
            _ => {
                let (middle, volume) = Self::classic(width, window, tools, cx);
                base.items_center()
                    .gap_4()
                    .child(self.now_playing(show_track, window, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .flex_none()
                            .w(middle)
                            .child(guarded(transport(&self.playback, false, cx)))
                            .child(guarded(seek).w_full()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(guarded(buttons))
                            .child(guarded(self.sound(volume, cx)))
                            .child(guarded(self.immersive_button(theme.metrics.control))),
                    )
            }
        };

        let bar = content
            .relative()
            .when_some(context_menu, |this, menu| this.child(menu))
            .children(self.more_menu(cx));
        match shape {
            // the floating bar keeps clear of the window's sides and bottom
            Shape::Island => div()
                .w_full()
                .flex_none()
                .px(ytm::ISLAND_INSET)
                .pb(ytm::ISLAND_INSET)
                .child(bar)
                .into_any_element(),
            _ => bar.into_any_element(),
        }
    }
}

/// The outline of the bar: a full-width band, the Material sheet with its rounded top, or the
/// floating bar rounded all round.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Band,
    Sheet,
    Island,
}

impl Shape {
    fn of(layout: YouTubeBarLayout) -> Self {
        match layout {
            YouTubeBarLayout::Floating => Self::Island,
            YouTubeBarLayout::Material => Self::Sheet,
            _ => Self::Band,
        }
    }

    fn round<E: Styled>(self, this: E) -> E {
        match self {
            Self::Band => this,
            Self::Sheet => this.rounded_t(ytm::SHEET_RADIUS),
            Self::Island => this.rounded(ytm::ISLAND_RADIUS),
        }
    }
}
