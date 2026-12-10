//! Immersive: the expanded player over the moving background, with the sidebar, title bar and
//! player bar faded away. The stage draws the visualizer and its veil behind the player's own
//! cover and tabs, and the transport in a dock along the bottom that hides itself while the
//! pointer rests.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, DispatchPhase, Div, Entity, MouseDownEvent, MouseExitEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollEvent, SharedString, SpringState,
    Task, Window, canvas, div, px,
};
use i18n::t;
use input::ToggleImmersive;
use state::{AppSettings, ImmersiveControlsAutohide, Maple, Playback};
use ui::{
    ActiveTheme as _, Button, Room, Scrubber, ScrubberState, Springs, TabBar, Text, VeilEdge,
    Visualizer, clock, snapped, veil,
};

use crate::chrome::{Chrome, Expanded, ExpandedPlayer, ExpandedTab, PlayerBar};
use crate::shared::transport::{clock_ems, end_clock, fraction, moved, transport};
use crate::shared::visualizer::VisualizerDrive;
use crate::shared::volume::{RisingVolume, VolumeHost, rising_volume};
use crate::shared::{self, ambient};

/// How many player bars tall the dock along the bottom is, which the player keeps clear of.
const DOCK: f32 = 1.7;
/// How far the controls sink as they hide.
const SINK: f32 = 24.;
/// The inset of the views bar around its buttons, which rounds it concentric with them.
const VIEWS_GAP: f32 = 2.;
/// The space between the volume and the leave button in the corner.
const CORNER_GAP: f32 = 8.;
/// The page's bottom padding and side padding, in rems, and how far the dock's row is lifted so
/// it stands level with the corner.
const PAGE_PAD: f32 = 1.5;
const PAGE_SIDE: f32 = 2.;
const DECK_LIFT: f32 = 2.;
/// The widest the seek bar and the transport over it grow.
const SEEK_MAX: f32 = 420.;
const VISUALIZER_MIN: f32 = 160.;
/// How tall the band under the controls is, as a share of the window. It carries the controls
/// over a visualizer that reaches the bottom edge, so it runs a good deal taller than the dock
/// and fades out well above it.
const VEIL: f32 = 0.34;
/// How hard that band blurs what passes under it. A bar of the visualizer is a hard edge and
/// needs a real radius before it stops reading through the controls over it.
const VEIL_BLUR: Pixels = px(12.);
/// How far ahead of the spectrum that band runs as the two come and go: it is at full strength
/// by the time this share of the spectrum shows.
const VEIL_LEAD: f32 = 10.;
/// How hard the docked controls blur once they are all but hidden, so their last frames fade
/// out soft rather than cut.
const DOCK_BLUR: Pixels = px(8.);
/// Below this the dock's blur is not worth a layer of its own.
const DOCK_BLUR_LEAST: Pixels = px(0.05);
const REST: Duration = Duration::from_millis(1000);
const WAKE_DEBOUNCE: Duration = Duration::from_millis(400);
/// How far the pointer has to travel, in pixels, before it wakes the controls, so the drift a
/// resting hand gives a trackpad or a sensitive mouse leaves them asleep.
const WAKE_TRAVEL: f64 = 3.;
const SPRING_REST: f32 = 0.001;
const SPRING_STALL: Duration = Duration::from_millis(64);

/// The Immersive stage the workspace draws in place of the plain expanded player.
pub(crate) struct ImmersiveStage {
    playback: Entity<Playback>,
    settings: Entity<AppSettings>,
    expanded: Entity<ExpandedPlayer>,
    seek: ScrubberState,
    pending: Option<f32>,
    over_seek: Option<f32>,
    volume: RisingVolume,
    over_transport: bool,
    over_corner: bool,
    last_moved: Instant,
    /// Where the pointer was when it last woke the controls, which motion is measured from.
    last_pos: Option<Point<Pixels>>,
    inside: bool,
    /// Whether the pointer left the window and has not moved inside it since. macOS answers
    /// `is_window_hovered` with whether the window has focus, so only the exit event tells there.
    left: bool,
    awake: bool,
    hidden: SpringState,
    spring_beat: Instant,
    rest: Option<Task<()>>,
    visualizer: VisualizerDrive,
    /// Whether Immersive was on at the last change of the player, so the stage hears it turn.
    shown: bool,
    /// How wide the corner drew with everything in it, measured a frame ago. Below `Room::Wide`
    /// the seek bar shares the corner's row and ends this far from it.
    corner_width: Rc<Cell<Pixels>>,
}

impl VolumeHost for ImmersiveStage {
    fn volume(&mut self) -> &mut RisingVolume {
        &mut self.volume
    }

    fn playback(&self) -> &Entity<Playback> {
        &self.playback
    }
}

impl ImmersiveStage {
    /// The height the dock along the bottom is given, which the player and the toasts keep
    /// clear of.
    pub(crate) fn dock_height(cx: &App) -> Pixels {
        cx.theme().metrics.player_bar * DOCK
    }

    pub(crate) fn new(
        playback: Entity<Playback>,
        expanded: Entity<ExpandedPlayer>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        let sponsorblock = Maple::global(cx).sponsorblock.clone();
        cx.observe(&sponsorblock, |_, _, cx| cx.notify()).detach();
        // the seek bar follows the position as it moves
        let ticks = playback.read(cx).ticks().clone();
        cx.observe(&ticks, |_, _, cx| cx.notify()).detach();
        let settings = Maple::global(cx).settings.clone();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Expanded>(|this, cx| {
            let shown = Expanded::is_open(cx) && Expanded::immersive(cx);
            if shown != this.shown {
                this.set_shown(shown, cx);
            }
        })
        .detach();

        Self {
            playback,
            settings,
            expanded,
            seek: ScrubberState::new("immersive-seek"),
            pending: None,
            over_seek: None,
            volume: RisingVolume::new("immersive-volume-slider"),
            over_transport: false,
            over_corner: false,
            last_moved: Instant::now(),
            last_pos: None,
            inside: true,
            left: false,
            awake: true,
            hidden: SpringState {
                position: 0.,
                velocity: 0.,
            },
            spring_beat: Instant::now(),
            rest: None,
            visualizer: VisualizerDrive::default(),
            shown: false,
            corner_width: Rc::new(Cell::new(Pixels::ZERO)),
        }
    }

    /// Starts the idle clock as Immersive comes on and stops it as it goes, so it never hides
    /// the cursor over the plain player. Either way the stage next shows with its controls up.
    fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.shown = shown;
        match shown {
            true => {
                self.flip(true);
                self.hidden = SpringState {
                    position: 0.,
                    velocity: 0.,
                };
                self.unpark();
                self.last_pos = None;
                self.stir(cx);
            }
            false => self.rest = None,
        }
        cx.notify();
    }

    fn stir(&mut self, cx: &mut Context<Self>) {
        if !self.awake {
            self.flip(true);
            cx.notify();
        }
        self.last_moved = Instant::now();
        self.rest = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(REST).await;
            this.update(cx, |this, cx| {
                if this.last_moved.elapsed() < REST {
                    return;
                }
                if this.busy() {
                    this.stir(cx);
                    return;
                }
                this.flip(false);
                // The pointer going idle takes the cursor with it; any motion
                // brings it back on its own.
                cx.hide_cursor();
                cx.notify();
            })
            .ok();
        }));
    }

    fn hover(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !window.is_window_hovered() || !window.is_window_active() {
            return;
        }
        let pad = cx.theme().metrics.pad;
        let seek = self.seek.hovered(event.position, pad);
        if moved(self.over_seek, seek) {
            self.over_seek = seek;
            cx.notify();
        }
        if self.left {
            self.left = false;
            cx.notify();
        }
        let travel = self
            .last_pos
            .map_or(f64::INFINITY, |last| (event.position - last).magnitude());
        if travel < WAKE_TRAVEL {
            if !self.awake {
                cx.hide_cursor();
            }
            return;
        }
        self.last_pos = Some(event.position);
        self.poke(cx);
    }

    /// Wakes the controls, at most once a debounce, for any input the listener gives the stage.
    pub(crate) fn poke(&mut self, cx: &mut Context<Self>) {
        if self.awake && self.last_moved.elapsed() < WAKE_DEBOUNCE {
            return;
        }
        self.stir(cx);
    }

    /// Whether anything under the pointer should hold the controls awake. A hover flag only
    /// counts while the pointer is over the window: one set when it left stays set, and a stale
    /// flag would keep the controls up for good.
    fn busy(&self) -> bool {
        let parked = self.volume.parked()
            || self.over_transport
            || self.over_corner
            || self.over_seek.is_some();
        (self.inside && parked) || self.volume.held || self.pending.is_some()
    }

    /// Clears hover state when the stage comes or goes. Its elements report their current hover
    /// state when they are mounted again.
    fn unpark(&mut self) {
        self.volume.unpark();
        self.over_transport = false;
        self.over_corner = false;
        self.over_seek = None;
    }

    /// Follows the pointer in and out of the window, once a frame. A hover flag clears on an
    /// event the pointer has to be present for, so the ones still set when it left the window are
    /// dropped here instead.
    fn watch(&mut self, window: &Window, cx: &mut Context<Self>) {
        let inside = window.is_window_hovered() && window.is_window_active() && !self.left;
        if inside == self.inside {
            return;
        }
        self.inside = inside;
        if !inside {
            self.unpark();
            self.last_pos = None;
            self.stir(cx);
        }
    }

    fn flip(&mut self, awake: bool) {
        if self.awake == awake {
            return;
        }
        self.awake = awake;
        self.spring_beat = Instant::now();
    }

    /// Steps the idle spring and answers how far the stage has sunk toward rest, 0 awake to 1
    /// asleep. It follows the pointer alone and never the autohide setting, so the leave button
    /// can ride it whatever the setting says about the controls.
    fn hidden(&mut self, window: &mut Window, cx: &App) -> f32 {
        let target = match self.awake {
            true => 0.,
            false => 1.,
        };

        if cx.reduce_motion() {
            self.hidden = SpringState {
                position: target,
                velocity: 0.,
            };
            self.spring_beat = Instant::now();
            return target;
        }

        let now = Instant::now();
        let elapsed = now.duration_since(self.spring_beat).min(SPRING_STALL);
        self.spring_beat = now;
        self.hidden = Springs::RESPONSIVE.step(self.hidden, target, elapsed.as_secs_f32());
        if Springs::RESPONSIVE.is_settled(self.hidden, target, SPRING_REST) {
            self.hidden = SpringState {
                position: target,
                velocity: 0.,
            };
        } else {
            window.request_animation_frame();
        }
        self.hidden.position.clamp(0., 1.)
    }

    fn commit_seek(&mut self, cx: &mut Context<Self>) {
        let Some(fraction) = self.pending.take() else {
            return;
        };
        self.playback
            .update(cx, |playback, cx| playback.seek_fraction(fraction, cx));
    }

    /// The transport buttons in a row that tells the stage while the pointer is over it.
    fn transport_row(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        div()
            .id("immersive-transport")
            .flex()
            .items_center()
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                this.over_transport = *hovering;
                cx.notify();
            }))
            .child(transport(&self.playback, true, cx))
    }

    fn seek(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let muted = theme.muted_foreground;
        let empty = muted.opacity(0.3);
        let text = theme.text(Text::Tiny);
        let playback = self.playback.read(cx);
        let seekable = playback.shown_track(cx).is_some();
        let (elapsed, total) = playback.shown_time(cx);
        let progress = self.pending.unwrap_or_else(|| fraction(elapsed, total));
        let time_left = self.settings.read(cx).player_bar_time_left();
        let end = end_clock(elapsed, total, time_left);
        let width = text * clock_ems(total, time_left);

        let bubble = self
            .over_seek
            .or(self.pending)
            .map(|at| (at, clock(total.mul_f32(at))));

        let label = move |id: &'static str, value: SharedString, align_end: bool| {
            ui::spoken(id, value)
                .w(width)
                .flex_none()
                .whitespace_nowrap()
                .text_size(text)
                .text_color(muted)
                .when_else(align_end, |this| this.text_right(), |this| this.text_left())
        };

        div()
            .id("immersive-seek")
            .role(Role::Group)
            .aria_label(t!("song-position"))
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .child(label("immersive-elapsed", clock(elapsed), true))
            .child(
                div().flex_1().min_w_0().child(
                    Scrubber::new(&self.seek, progress)
                        .name(t!("song-position"))
                        .value(clock(elapsed))
                        .colors(theme.progress_bar, empty, theme.foreground)
                        .ranges(
                            Maple::global(cx).sponsorblock.read(cx).ranges(cx),
                            theme.foreground.opacity(0.4),
                        )
                        .enabled(seekable)
                        .look(self.settings.read(cx).seek_style())
                        .playing(self.playback.read(cx).wants_playing())
                        .when_some(bubble, |this, (at, text)| this.bubble(at, text))
                        .on_move(cx.listener(|this, fraction: &f32, _, cx| {
                            this.pending = Some(*fraction);
                            cx.notify();
                        }))
                        .on_release(
                            cx.listener(|this, _: &MouseUpEvent, _, cx| this.commit_seek(cx)),
                        ),
                ),
            )
            .child(
                label("immersive-total", end.text, false)
                    .when_some(end.spoken, |this, spoken| this.aria_value(spoken)),
            )
    }

    /// The seek bar and the transport. From `Room::Wide` up they stack in the middle, the
    /// transport under the seek bar with the volume at the row's right end, at most `deck` wide.
    /// A narrower window lies them the way the stacked player bar does: the transport on a row
    /// of its own, and the seek bar under it ending short of the corner, which takes the volume.
    fn controls(
        &self,
        room: Room,
        deck: Pixels,
        hide: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = *cx.theme();
        let centred = room.fits(Room::Wide);
        let stack = div().flex().flex_col().items_center().gap_3().w_full();
        let stack = match centred {
            true => stack.child(self.seek(cx)).child(
                self.transport_row(cx)
                    .relative()
                    .w_full()
                    .justify_center()
                    .child(
                        div()
                            .absolute()
                            .right_0()
                            .top_0()
                            .bottom_0()
                            .flex()
                            .items_center()
                            .child(self.sound(cx)),
                    ),
            ),
            false => {
                let clear = self.corner_width.get() + px(CORNER_GAP) * 2.;
                stack
                    .child(self.transport_row(cx).w_full().justify_center())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .w_full()
                            .h(theme.metrics.control_small)
                            .pr(clear)
                            .child(self.seek(cx)),
                    )
            }
        };

        div()
            .id("immersive-controls")
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .when(centred, |this| this.max_w(deck))
            .flex_none()
            .child(stack.opacity(1. - hide))
    }

    fn sound(&self, cx: &mut Context<Self>) -> impl IntoElement {
        rising_volume(&self.volume, &self.playback, ambient::shown(cx), cx)
    }

    /// The bottom right corner: the volume below `Room::Wide` and the leave button, in one row
    /// level with where the player bar keeps its Immersive button, so the two share one spot.
    /// The volume sinks and fades with the controls; the leave button follows the idle spring
    /// instead, so a pointer move still brings it back when the controls are set to stay
    /// hidden. The row occludes, so hovering it never reaches whatever sits behind it.
    fn corner(
        &self,
        hide: f32,
        idle: f32,
        room: Room,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = *cx.theme();
        let frosted = ambient::shown(cx);
        let sunk = |element: Div, by: f32| element.relative().top(px(SINK) * by).opacity(1. - by);
        let drop = PlayerBar::immersive_drop(window, cx);
        let narrow = !room.fits(Room::Wide);
        let width = self.corner_width.clone();

        div()
            .id("immersive-corner")
            .occlude()
            .absolute()
            .bottom(-drop)
            .right_5()
            .h(snapped(theme.metrics.player_bar, window))
            .flex()
            .items_center()
            .gap(px(CORNER_GAP))
            .on_hover(cx.listener(|this, hovering: &bool, _, cx| {
                this.over_corner = *hovering;
                cx.notify();
            }))
            // The seek bar reads how wide the whole corner is, so only a corner with everything
            // in it says.
            .when(hide < 1. && idle < 1., |this| {
                this.child(
                    canvas(
                        move |bounds, _, _| width.set(bounds.size.width),
                        |_, _, _, _| {},
                    )
                    .absolute()
                    .size_full(),
                )
            })
            .when(narrow && hide < 1., |this| {
                this.child(sunk(div().child(self.sound(cx)), hide))
            })
            .when(idle < 1., |this| {
                this.child(sunk(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(CORNER_GAP))
                        .child(views(frosted, cx))
                        .child(
                            Button::new("leave-immersive")
                                .ghost()
                                .when(frosted, Button::frosted)
                                .small()
                                .icon("icons/minimize.svg")
                                .tooltip_above("player-immersive-leave")
                                .on_click(|_, window, cx| {
                                    window.dispatch_action(Box::new(ToggleImmersive), cx)
                                }),
                        ),
                    idle,
                ))
            })
    }

    /// The visualizer along the bottom edge and the veil that keeps its bars from reading
    /// through the controls, both drawn for as long as any of the spectrum shows.
    fn spectrum(
        &mut self,
        hide: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = *cx.theme();
        let style = self.settings.read(cx).visualizer_style();
        // The spectrum runs only while Immersive shows it.
        match style
            .shown()
            .then(|| self.playback.read(cx).spectrum(cx))
            .flatten()
        {
            Some(spectrum) => self.visualizer.show(cx.entity_id(), spectrum, window),
            None => self.visualizer.hide(),
        }
        let presence = self.visualizer.presence();
        if presence <= 0. {
            return Vec::new();
        }
        let viewport = window.viewport_size();
        let band = viewport.height * VEIL;
        // The visualizer and its veil sit flush with the window's bottom corners.
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let corner = crate::chrome::window_radius(self.settings.read(cx), cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let corner: Option<Pixels> = None;
        let tint = match ambient::shown(cx) {
            true => theme.tint.map(|tint| theme.primary_of(tint)),
            false => None,
        };
        let mut layers = vec![
            Visualizer::new(self.visualizer.levels(), band.max(px(VISUALIZER_MIN)))
                .opacity(presence)
                .style_kind(style)
                .when_some(tint, |this, tint| this.tint(tint))
                .when_some(corner, |this, radius| this.corner_radius(radius))
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .into_any_element(),
        ];
        // Straight over the visualizer and under the controls: a backdrop blurs only what is
        // painted before it. The band fades with the controls, so hidden ones take it along.
        if hide < 1. && shared::effects() {
            layers.push(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(band)
                    .opacity((1. - hide) * (presence * VEIL_LEAD).min(1.))
                    .child(veil(
                        VeilEdge::Bottom,
                        band,
                        VEIL_BLUR,
                        theme.background,
                        corner,
                        window,
                    ))
                    .into_any_element(),
            );
        }
        layers
    }
}

impl Render for ImmersiveStage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let room = Chrome::window_room(window);
        self.watch(window, cx);
        let idle = self.hidden(window, cx);
        let hide = match self.settings.read(cx).immersive_controls_autohide() {
            ImmersiveControlsAutohide::Automatic => idle,
            ImmersiveControlsAutohide::AlwaysShown => 0.,
            ImmersiveControlsAutohide::AlwaysHidden => 1.,
        };
        let rem = window.rem_size();
        let deck = px(SEEK_MAX)
            .min(viewport.width - rem * (PAGE_SIDE * 2.))
            .max(Pixels::ZERO);
        // The dock's row ends as much nearer the window's bottom edge as the corner sits lower,
        // so the transport along the bottom stays level with the corner.
        let foot = rem * PAGE_PAD + px(DECK_LIFT) - PlayerBar::immersive_drop(window, cx);
        let spectrum = self.spectrum(hide, window, cx);
        let stage = cx.entity();

        div()
            .id("immersive")
            .role(Role::Group)
            .aria_label(t!("player-immersive"))
            .absolute()
            .inset_0()
            // The player over the stage takes the pointer for its own controls, so the stage
            // hears the pointer for the whole window rather than through its own hitbox.
            .child(
                canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let moving = stage.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble {
                                moving.update(cx, |this, cx| this.hover(event, window, cx));
                            }
                        });
                        let pressing = stage.clone();
                        // Capture phase: every press stirs the idle timer, even one a control
                        // underneath swallows for itself.
                        window.on_mouse_event(move |_: &MouseDownEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                pressing.update(cx, |this, cx| this.poke(cx));
                            }
                        });
                        let scrolling = stage.clone();
                        // A trackpad reports fingers that only touch it as a scroll that moves
                        // nothing.
                        window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble
                                && event.delta.pixel_delta(window.line_height()) != Point::default()
                            {
                                scrolling.update(cx, |this, cx| this.poke(cx));
                            }
                        });
                        let leaving = stage;
                        window.on_mouse_event(move |_: &MouseExitEvent, phase, _, cx| {
                            if phase == DispatchPhase::Bubble {
                                leaving.update(cx, |this, cx| {
                                    this.left = true;
                                    cx.notify();
                                });
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .children(spectrum)
            .child(self.expanded.clone())
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(foot)
                    .flex()
                    .justify_center()
                    .when_else(
                        room.fits(Room::Wide),
                        |this| this.px_8(),
                        |this| this.px_5(),
                    )
                    .map(|this| match DOCK_BLUR * hide {
                        blur if blur > DOCK_BLUR_LEAST && hide < 1. && shared::effects() => {
                            this.blur(blur)
                        }
                        _ => this,
                    })
                    .when(hide < 1., |this| {
                        this.child(
                            div()
                                .relative()
                                .w_full()
                                .flex()
                                .justify_center()
                                .top(px(SINK) * hide)
                                .child(self.controls(room, deck, hide, cx)),
                        )
                    }),
            )
            .when(idle < 1. || hide < 1., |this| {
                this.child(self.corner(hide, idle, room, window, cx))
            })
    }
}

/// The views Immersive shows beside the cover, as icons in one bar: the artwork alone, lyrics
/// while they are on, up next and related.
fn views(frosted: bool, cx: &App) -> impl IntoElement {
    let theme = *cx.theme();
    let shown = Expanded::view(cx).map(|_| crate::chrome::expanded::shown_tab(cx));
    let lyrics = Maple::global(cx).settings.read(cx).lyrics_enabled();
    let view = move |id: &'static str, icon: &'static str, hint: &'static str, view| {
        let on = shown == view;
        Button::new(id)
            .ghost()
            .when(frosted, Button::frosted)
            .small()
            .icon(icon)
            .tooltip_above(hint)
            .selected(on)
            .rounded(theme.radius)
            .tint(match on {
                true => theme.foreground,
                false => theme.muted_foreground,
            })
            .on_click(move |_, _, cx| Expanded::set_view(view, cx))
    };

    TabBar::new("immersive-views")
        .name(t!("player-immersive-views"))
        .when(frosted, TabBar::blurred)
        .rounded(theme.radius + px(VIEWS_GAP))
        .items(
            [
                Some(view(
                    "immersive-artwork",
                    "icons/disc-3.svg",
                    "player-immersive-artwork",
                    None,
                )),
                lyrics.then(|| {
                    view(
                        "immersive-lyrics",
                        "icons/mic-vocal.svg",
                        "player-tab-lyrics",
                        Some(ExpandedTab::Lyrics),
                    )
                }),
                Some(view(
                    "immersive-up-next",
                    "icons/list-music.svg",
                    "player-tab-up-next",
                    Some(ExpandedTab::UpNext),
                )),
                Some(view(
                    "immersive-related",
                    "icons/radio.svg",
                    "player-tab-related",
                    Some(ExpandedTab::Related),
                )),
            ]
            .into_iter()
            .flatten(),
        )
}
