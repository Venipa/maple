//! The YouTube Music bar: transport and the time on the left, the song with its thumbs and
//! menu in the middle, volume, repeat, shuffle and the player chevron on the right, and the seek
//! line along the top edge. Clicking the bar anywhere the controls leave bare opens the expanded
//! player.

use gpui::prelude::*;
use gpui::{App, Context, Div, MouseButton, Stateful, Window, div, px};
use state::{Maple, PlayerStyle};
use ui::{ActiveTheme as _, Button, Room};

use super::{PlayerBar, VOLUME_WIDTH, Volume};
use crate::chrome::{Chrome, Expanded};
use crate::shared::transport::{next, previous, repeat, shuffle, toggle};

/// The width of the border along the bar's top, which the seek line covers.
const BORDER: gpui::Pixels = px(1.);

/// The share of the bar's width the song in the middle takes.
const CENTRE_SHARE: f32 = 0.36;

impl PlayerBar {
    /// Fills `base`, the bar's surface, with the YouTube Music layout.
    pub(super) fn youtube_bar(
        &mut self,
        base: Stateful<Div>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let theme = *cx.theme();
        let room = Chrome::window_room(window);
        let open = Expanded::is_open(cx);
        let playback = self.playback.clone();
        let shown = playback.read(cx).shown_track(cx);
        let track_id = shown.as_ref().and_then(|track| track.id.clone());
        let rating = track_id.as_deref().is_some_and(|id| {
            Maple::global(cx)
                .session
                .read(cx)
                .capabilities_of(state::Shelf::of(id))
                .dislike
        });
        let centre = window.viewport_size().width * CENTRE_SHARE;

        let left = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .child(previous(&playback, false, cx))
            .child(toggle(&playback, true, false, cx))
            .child(next(&playback, false, cx))
            .when(room.fits(Room::Roomy), |this| {
                this.child(div().ml_2().child(self.clock.clone()))
            });

        let middle = div()
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .gap_3()
            .w(centre)
            .min_w_0()
            .child(guarded(self.artwork(window, cx)).flex_none())
            .when(room.fits(Room::Snug), |this| {
                this.child(guarded(self.track_details(false, true, cx)).flex_initial())
            })
            .when(room.fits(Room::Roomy), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .when(rating, |this| this.child(self.thumbs_down(cx)))
                        .child(self.thumbs_up(cx))
                        .child(
                            Button::new("player-more")
                                .ghost()
                                .small()
                                .icon("icons/ellipsis.svg")
                                .tooltip_above("player-more")
                                .tint(theme.muted_foreground)
                                .disabled(shown.is_none())
                                .on_click(cx.listener(|this, event: &gpui::ClickEvent, _, cx| {
                                    this.open_playing_menu(event.position(), cx);
                                })),
                        ),
                )
            });

        let sound = match room.fits(Room::Wide) {
            true => self.sound(Volume::Slider(px(VOLUME_WIDTH)), cx),
            false => self.sound(Volume::Rising, cx),
        };
        let right = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_end()
            .gap_1()
            .when(room.fits(Room::Snug), |this| {
                this.child(guarded(sound).flex_none())
            })
            .when(room.fits(Room::Roomy), |this| {
                this.child(repeat(&playback, false, cx))
                    .child(shuffle(&playback, false, cx))
            })
            .child(
                Button::new("player-expand")
                    .ghost()
                    .small()
                    .icon(match open {
                        true => "icons/chevron-down.svg",
                        false => "icons/chevron-up.svg",
                    })
                    .tooltip_above(match open {
                        true => "player-collapse",
                        false => "player-expand",
                    })
                    .expanded(open)
                    .on_click(|_, _, cx| Expanded::toggle(cx)),
            );

        base.items_center()
            .gap_4()
            .on_click(|_, _, cx| Expanded::toggle(cx))
            .child(left)
            .child(middle)
            .child(right)
            .child(
                // The line lies on the top edge, over the bar's border, with its hit area below.
                guarded(self.edge.clone())
                    .absolute()
                    .top(-BORDER)
                    .left_0()
                    .right_0(),
            )
    }

    /// The thumbs-up that likes the playing track, which in YouTube Music is what puts it in
    /// Liked songs. Liking a track takes a dislike back, since YouTube keeps one rating.
    fn thumbs_up(&self, cx: &Context<Self>) -> Button {
        let theme = *cx.theme();
        let playback = self.playback.clone();
        let library = Maple::global(cx).library.clone();
        let id = playback.read(cx).shown_track(cx).and_then(|track| track.id);
        let saved = id.as_deref().is_some_and(|id| library.read(cx).saved(id));

        Button::new("toggle-liked-track")
            .ghost()
            .small()
            .icon(match saved {
                true => "icons/thumbs-up-filled.svg",
                false => "icons/thumbs-up.svg",
            })
            .tooltip_above(match saved {
                true => "player-unlike",
                false => "player-like",
            })
            .tint(match saved {
                true => theme.foreground,
                false => theme.muted_foreground,
            })
            .disabled(id.is_none())
            .on_click(move |_, _, cx| {
                let Some(track) = playback.read(cx).track().cloned() else {
                    return;
                };
                if let Some(id) = track.id.clone().filter(|id| playback.read(cx).disliked(id)) {
                    playback.update(cx, |playback, cx| playback.toggle_dislike(&id, cx));
                }
                library.update(cx, |library, cx| library.toggle(track, cx));
            })
    }

    /// The thumbs-down, lit while the listener has disliked the playing track. Disliking a liked
    /// track drops the like first, since YouTube keeps one rating.
    fn thumbs_down(&self, cx: &Context<Self>) -> Button {
        let theme = *cx.theme();
        let playback = self.playback.clone();
        let library = Maple::global(cx).library.clone();
        let id = playback.read(cx).shown_track(cx).and_then(|track| track.id);
        let disliked = id
            .as_deref()
            .is_some_and(|id| playback.read(cx).disliked(id));

        Button::new("toggle-disliked-track")
            .ghost()
            .small()
            .icon(match disliked {
                true => "icons/thumbs-down-filled.svg",
                false => "icons/thumbs-down.svg",
            })
            .tooltip_above(match disliked {
                true => "player-undislike",
                false => "player-dislike",
            })
            .tint(match disliked {
                true => theme.foreground,
                false => theme.muted_foreground,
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
            })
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

/// Whether the player bar draws the YouTube Music layout.
pub(crate) fn is_youtube(cx: &App) -> bool {
    Maple::global(cx).settings.read(cx).player_style() != PlayerStyle::Quiet
}
