//! The YouTube Music bar: the song on the left, transport with a round play button in the
//! centre followed, after a gap, by the thumbs as a connected pair, the time, volume and the
//! player chevron on the right, and the seek line along the top edge. Shuffle, repeat and the
//! thumbs leave together below `Room::Roomy`. Clicking the bar anywhere the controls leave bare opens the expanded player and
//! right-clicking it opens the track menu.

use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, Context, Div, MouseButton, MouseDownEvent,
    Stateful, Window, div, px,
};
use i18n::t;
use input::ShowMembers;
use router::{Destination, SettingsPage, navigate};
use state::{Maple, PlayerStyle, Repeat, YouTubeBarLayout};
use ui::{
    ActiveTheme as _, Button, Connected, Menu, MenuItem, Motion, Popup, Room, ease_out_cubic,
};

use super::{PlayerBar, VOLUME_WIDTH, Volume};
use crate::chrome::Expanded;
use crate::chrome::expanded::ExpandedTab;
use crate::shared::transport::{next, previous, repeat, shuffle, toggle, toggle_like};

/// The width of the bar's top border, transparent here, which the seek line lies over.
const BORDER: gpui::Pixels = px(1.);

/// How many controls tall the round play button is, and the share of the foreground it lifts to.
const PLAY_SCALE: f32 = 1.46;
const PLAY_HOVER: f32 = 0.85;
/// How many controls across the transport's other circles are, outside the Material group.
const RING_SCALE: f32 = 1.125;
/// How small a thumb's filled icon starts when it turns on, before it settles to full size.
const GROW_FROM: f32 = 0.8;
/// How many controls tall the Material transport group is: M3's small button, as tall as the
/// other layouts' play button.
const GROUP_SCALE: f32 = 1.25;
/// The corners of the floating bar and of the Material sheet's top edge.
pub(super) const ISLAND_RADIUS: gpui::Pixels = px(14.);
pub(super) const SHEET_RADIUS: gpui::Pixels = px(16.);
/// How far the floating bar keeps from the window's sides and bottom.
pub(super) const ISLAND_INSET: gpui::Pixels = px(12.);

impl PlayerBar {
    /// Fills `base`, the bar's surface, with the YouTube Music layout the listener chose.
    pub(super) fn youtube_bar(
        &mut self,
        base: Stateful<Div>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let room = Room::of(self.span_width(window));
        let layout = youtube_layout(cx);
        let open = Expanded::is_open(cx);
        let playback = self.playback.clone();
        let wide = room.fits(Room::Roomy);
        let song = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap_3()
            .child(self.artwork(window, cx))
            .when(room.fits(Room::Snug), |this| {
                this.child(guarded(self.track_details(false, true, cx)).flex_initial())
            });
        let rating = wide.then(|| self.rating(cx));
        let play = self.play_button(cx);
        let clock = wide.then(|| self.clock.clone());
        let sound = room.fits(Room::Snug).then(|| {
            let volume = match room.fits(Room::Wide) {
                true => Volume::Slider(px(VOLUME_WIDTH)),
                false => Volume::Rising,
            };
            guarded(self.sound(volume, cx)).flex_none()
        });
        let more = self.more_button(cx);
        let control = cx.theme().metrics.control;
        // The transport's circles outside the Material group, a little bigger than a control.
        let ring = |button: Button| button.rounded_full().size(control * RING_SCALE);
        let expand = Button::new("player-expand")
            .ghost()
            .small()
            .rounded_full()
            .size(control)
            .icon(match open {
                true => "icons/chevron-down.svg",
                false => "icons/chevron-up.svg",
            })
            .tooltip_above(match open {
                true => "player-collapse",
                false => "player-expand",
            })
            .expanded(open)
            .on_click(|_, _, cx| Expanded::toggle(cx));
        // Immersive sits by the chevron, since it is a way of showing the expanded player.
        let immersive = || guarded(self.immersive_button(control));
        let side = || div().flex().flex_1().min_w_0().items_center();
        let cluster = || div().flex().flex_none().items_center().gap_1();

        let (left, middle, right) = match layout {
            // Transport and time first, the song with its rating in the middle, the tools last.
            YouTubeBarLayout::Ytm2025 => (
                side()
                    .gap_1()
                    .child(ring(previous(&playback, false, cx)))
                    .child(play)
                    .child(ring(next(&playback, false, cx)))
                    .children(clock.map(|clock| div().ml_2().child(clock))),
                div()
                    .flex()
                    .flex_initial()
                    .min_w_0()
                    .items_center()
                    .child(song)
                    .children(rating.map(|rating| rating.ml_3())),
                side()
                    .justify_end()
                    .gap_2()
                    .children(sound)
                    .when(wide, |this| {
                        this.child(ring(repeat(&playback, false, cx)))
                            .child(ring(shuffle(&playback, false, cx)))
                    })
                    .child(more)
                    .child(immersive())
                    .child(expand),
            ),
            // The song keeps its rating; the transport is one connected group with play inside.
            YouTubeBarLayout::Material => (
                side()
                    .gap_3()
                    .child(song)
                    .children(rating.map(|rating| rating.flex_none())),
                cluster().child(guarded(self.transport_group(wide, cx))),
                side()
                    .justify_end()
                    .gap_2()
                    .children(clock)
                    .children(sound)
                    .child(more)
                    .child(immersive())
                    .child(expand),
            ),
            YouTubeBarLayout::Ytm2026 | YouTubeBarLayout::Floating => (
                side().gap_3().child(song),
                cluster()
                    .when(wide, |this| this.child(ring(shuffle(&playback, false, cx))))
                    .child(ring(previous(&playback, false, cx)))
                    .child(play)
                    .child(ring(next(&playback, false, cx)))
                    .when(wide, |this| this.child(ring(repeat(&playback, false, cx))))
                    .children(rating.map(|rating| rating.ml_3())),
                side()
                    .justify_end()
                    .gap_2()
                    .children(clock)
                    .children(sound)
                    .child(more)
                    .child(immersive())
                    .child(expand),
            ),
        };
        // The seek line keeps clear of a rounded bar's corners.
        let inset = match layout {
            YouTubeBarLayout::Floating => ISLAND_RADIUS,
            YouTubeBarLayout::Material => SHEET_RADIUS,
            _ => gpui::Pixels::ZERO,
        };
        // Without that inset the line runs into the window's edges, so its ends are square.
        let flush = inset == gpui::Pixels::ZERO;
        self.edge.update(cx, |line, cx| line.set_flush(flush, cx));

        base.items_center()
            .gap_4()
            .on_click(|_, _, cx| Expanded::toggle(cx))
            // Right-clicking the bare bar opens the track menu, as the cover and title do.
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    this.open_playing_menu(event.position, cx);
                }),
            )
            .child(left)
            .child(middle)
            .child(right)
            .child(
                // The line is the bar's top edge, with no hairline under it, and its hit area below.
                guarded(self.edge.clone())
                    .absolute()
                    .top(-BORDER)
                    .left(inset)
                    .right(inset),
            )
    }

    /// Like and dislike, dislike only where the provider takes it: joined into an M3 connected
    /// pair in the Material layout, and plain icons like the transport's in the others.
    fn rating(&self, cx: &Context<Self>) -> Div {
        let id = self
            .playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.id);
        let dislikes = id.as_deref().is_some_and(|id| {
            Maple::global(cx)
                .session
                .read(cx)
                .capabilities_of(state::Shelf::of(id))
                .dislike
        });
        let (up, liked) = self.thumbs_up(cx);
        let (down, disliked) = self.thumbs_down(cx);
        if youtube_layout(cx) != YouTubeBarLayout::Material {
            let control = cx.theme().metrics.control;
            let (up, down) = (
                up.rounded_full().size(control),
                down.rounded_full().size(control),
            );
            return guarded(
                div()
                    .id("track-rating")
                    .role(gpui::accesskit::Role::Group)
                    .aria_label(t!("player-rating"))
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(dislikes, |this| {
                        this.child(Thumb::new("toggle-disliked-track", down, disliked))
                    })
                    .child(Thumb::new("toggle-liked-track", up, liked)),
            );
        }
        guarded(
            Connected::new("track-rating")
                .name(t!("player-rating"))
                .when(dislikes, |this| this.half(down, disliked))
                .half(up, liked),
        )
    }

    /// The play button: a circle in the cover's colour.
    fn play_button(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let big = cx.theme().metrics.control * PLAY_SCALE;
        let (tint, ink) = self.play_colors(cx);
        toggle(&self.playback, true, false, cx)
            .fill(tint, tint.opacity(PLAY_HOVER))
            .tint(ink)
            .rounded_full()
            .size(big)
            .into_any_element()
    }

    /// The cover's colour the play button fills with, and whichever of the theme's two inks
    /// stands further from it.
    fn play_colors(&self, cx: &Context<Self>) -> (gpui::Hsla, gpui::Hsla) {
        let theme = *cx.theme();
        let tint = self
            .playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.cover)
            .and_then(|cover| ui::cover_palette(&cover, cx))
            .and_then(|palette| palette.primary)
            .unwrap_or(theme.foreground);
        let ink = match (tint.l - theme.background.l).abs() > (tint.l - theme.foreground.l).abs() {
            true => theme.background,
            false => theme.foreground,
        };
        (tint, ink)
    }

    /// The Material transport: shuffle, previous, play, next and repeat as one M3 connected
    /// group, play wider in the cover's colour. Play rounds into a pill while it plays, and
    /// shuffle and repeat fill and round while on. A narrow bar leaves shuffle and repeat out.
    fn transport_group(&self, wide: bool, cx: &Context<Self>) -> Connected {
        let playback = &self.playback;
        let held = playback.read(cx);
        let (playing, shuffled, repeating) = (
            held.wants_playing(),
            held.shown_shuffle(cx),
            held.shown_repeat(cx) != Repeat::Off,
        );
        let (tint, ink) = self.play_colors(cx);
        Connected::new("transport")
            .name(t!("player-transport"))
            .height(cx.theme().metrics.control * GROUP_SCALE)
            .filled()
            .when(wide, |group| {
                group.half(shuffle(playback, false, cx), shuffled)
            })
            .half(previous(playback, false, cx), false)
            .lead(
                toggle(playback, true, false, cx),
                playing,
                tint,
                tint.opacity(PLAY_HOVER),
                ink,
            )
            .half(next(playback, false, cx), false)
            .when(wide, |group| {
                group.half(repeat(playback, false, cx), repeating)
            })
    }

    /// The ⋯ button at the end of the bar, which opens the menu of the player's other places.
    fn more_button(&self, cx: &Context<Self>) -> impl IntoElement {
        guarded(
            Button::new("player-more")
                .ghost()
                .small()
                .rounded_full()
                .size(cx.theme().metrics.control)
                .icon("icons/ellipsis-vertical.svg")
                .tooltip_above("player-more")
                .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    this.more = Some(event.position());
                    cx.notify();
                })),
        )
    }

    /// The ⋯ menu: the expanded player's tabs, listening together where it is on, the equalizer
    /// and the sound settings, where the output device is chosen.
    pub(super) fn more_menu(&self, cx: &Context<Self>) -> Option<Popup> {
        let position = self.more?;
        let lyrics = self.settings.read(cx).lyrics_enabled();
        let together =
            state::sessions_enabled() && Maple::global(cx).listening.read(cx).available(cx);
        let reveal = |tab: ExpandedTab, key: &'static str, icon: &'static str| {
            MenuItem::new(key, i18n::lookup(key, None))
                .icon(icon)
                .on_click(move |_, _, cx| Expanded::reveal(tab, cx))
        };
        let menu = Menu::new("player-more-menu")
            .item(reveal(
                ExpandedTab::UpNext,
                "player-tab-up-next",
                "icons/list-music.svg",
            ))
            .when(lyrics, |menu| {
                menu.item(reveal(
                    ExpandedTab::Lyrics,
                    "player-tab-lyrics",
                    "icons/mic-vocal.svg",
                ))
            })
            .item(reveal(
                ExpandedTab::Related,
                "player-tab-related",
                "icons/radio.svg",
            ))
            .item(MenuItem::separator("player-more-separator"))
            .when(together, |menu| {
                menu.item(
                    MenuItem::new("player-sessions", t!("player-sessions"))
                        .icon("icons/users-round-collaboration.svg")
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ShowMembers), cx)
                        }),
                )
            })
            .item(
                MenuItem::new("settings-equalizer", t!("settings-equalizer"))
                    .icon("icons/sliders-horizontal.svg")
                    .on_click(|_, _, cx| navigate(Destination::Equalizer, cx)),
            )
            .item(
                MenuItem::new("player-sound-settings", t!("player-sound-settings"))
                    .icon("icons/speaker.svg")
                    .on_click(|_, _, cx| navigate(Destination::Settings(SettingsPage::Sound), cx)),
            );
        Some(
            Popup::new(position, menu).on_close(cx.listener(|this, _, _, cx| {
                this.more = None;
                cx.notify();
            })),
        )
    }

    /// The thumbs-up that likes the playing track, which in YouTube Music is what puts it in
    /// Liked songs, with whether it is liked. Liking a track takes a dislike back, since
    /// YouTube keeps one rating.
    fn thumbs_up(&self, cx: &Context<Self>) -> (Button, bool) {
        let playback = self.playback.clone();
        let library = Maple::global(cx).library.clone();
        let id = playback.read(cx).shown_track(cx).and_then(|track| track.id);
        let saved = id.as_deref().is_some_and(|id| library.read(cx).saved(id));

        let button = Button::new("toggle-liked-track")
            .ghost()
            .small()
            .tint(match saved {
                true => cx.theme().primary,
                false => cx.theme().muted_foreground,
            })
            .icon(match saved {
                true => "icons/thumbs-up-filled.svg",
                false => "icons/thumbs-up.svg",
            })
            .tooltip_above(match saved {
                true => "player-unlike",
                false => "player-like",
            })
            .disabled(id.is_none())
            .on_click(move |_, _, cx| toggle_like(&playback, cx));
        (button, saved)
    }

    /// The thumbs-down with whether the listener has disliked the playing track. Disliking a
    /// liked track drops the like first, since YouTube keeps one rating.
    fn thumbs_down(&self, cx: &Context<Self>) -> (Button, bool) {
        let playback = self.playback.clone();
        let library = Maple::global(cx).library.clone();
        let id = playback.read(cx).shown_track(cx).and_then(|track| track.id);
        let disliked = id
            .as_deref()
            .is_some_and(|id| playback.read(cx).disliked(id));

        let button = Button::new("toggle-disliked-track")
            .ghost()
            .small()
            .tint(match disliked {
                true => cx.theme().primary,
                false => cx.theme().muted_foreground,
            })
            .icon(match disliked {
                true => "icons/thumbs-down-filled.svg",
                false => "icons/thumbs-down.svg",
            })
            .tooltip_above(match disliked {
                true => "player-undislike",
                false => "player-dislike",
            })
            .disabled(id.is_none())
            .on_click(move |_, _, cx| {
                let Some(track) = playback.read(cx).track().cloned() else {
                    return;
                };
                let Some(id) = track.id.clone() else {
                    return;
                };
                let liked = library.read(cx).saved(&id);
                if liked && !playback.read(cx).disliked(&id) {
                    library.update(cx, |library, cx| library.toggle(track, cx));
                }
                playback.update(cx, |playback, cx| playback.toggle_dislike(&id, cx));
            });
        (button, disliked)
    }
}

/// A thumb outside the Material layout. Turning on, its filled icon grows in from a little
/// smaller and settles, with no overshoot.
#[derive(IntoElement)]
struct Thumb {
    id: &'static str,
    button: Button,
    on: bool,
}

impl Thumb {
    fn new(id: &'static str, button: Button, on: bool) -> Self {
        Self { id, button, on }
    }
}

impl RenderOnce for Thumb {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { id, button, on } = self;
        let key = gpui::ElementId::Name(format!("{id}-grow").into());
        // how often it turned on, so each time starts the grow anew
        let turns =
            window
                .use_keyed_state(key, cx, |_, _| (on, 0u64))
                .update(cx, |(was, turns), _| {
                    if on && !*was {
                        *turns += 1;
                    }
                    *was = on;
                    *turns
                });
        let thumb = div().flex_none().child(button);
        match on && turns > 0 && !cx.reduce_motion() {
            true => thumb
                .with_animation(
                    gpui::ElementId::NamedInteger(id.into(), turns),
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    |thumb, t| thumb.layer_scale(GROW_FROM + (1. - GROW_FROM) * t),
                )
                .into_any_element(),
            false => thumb.into_any_element(),
        }
    }
}

/// Keeps a press on `part` from reaching the bar, so the controls and links in it keep their
/// own clicks and only the bare bar opens the player.
pub(super) fn guarded(part: impl IntoElement) -> Div {
    guard(div().min_w_0()).child(part)
}

/// Keeps a press on `part` from reaching the bar, for a part that is already an element.
pub(super) fn guard<E: InteractiveElement>(part: E) -> E {
    part.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// The YouTube Music layout the listener chose.
pub(crate) fn youtube_layout(cx: &App) -> YouTubeBarLayout {
    Maple::global(cx).settings.read(cx).youtube_bar_layout()
}

/// Whether the player bar draws the YouTube Music layout.
pub(crate) fn is_youtube(cx: &App) -> bool {
    Maple::global(cx).settings.read(cx).player_style() != PlayerStyle::Quiet
}
