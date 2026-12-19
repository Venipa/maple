use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Entity, Global, ObjectFit, Pixels, RenderImage, Task, Window, div,
    img, px, svg,
};
use i18n::t;
use state::{Availability, Maple, PlaybackState, Video, VideoMode};
use ui::{ActiveTheme as _, Artwork, Button, Motion, Spinner, TabBar, Text, ease_out_cubic, mix};

/// How large the lock beside a locked switch stands, as a share of the small text size.
const LOCK: f32 = 1.;
/// How often the picture is looked at while it plays. Music videos run at 24 to 30 frames a
/// second, so this never misses a picture and keeps the window from redrawing at the display's
/// own rate.
const TICK: Duration = Duration::from_millis(20);

/// Whether the video fills the whole window, over the chrome. The video button and the shortcut
/// turn it on, Escape and the exit button turn it off.
#[derive(Clone, Copy, Default)]
pub(crate) struct VideoStage(bool);

impl Global for VideoStage {}

impl VideoStage {
    pub(crate) fn on(cx: &App) -> bool {
        cx.try_global::<Self>().is_some_and(|stage| stage.0)
    }

    /// Flips the mode. It only turns on while a video is showing.
    pub(crate) fn toggle(cx: &mut App) {
        let on = !Self::on(cx) && Maple::global(cx).video.read(cx).showing();
        if on {
            crate::layers::raise(crate::layers::Layer::Video, cx);
        }
        cx.set_global(Self(on));
    }

    pub(crate) fn leave(cx: &mut App) {
        if Self::on(cx) {
            cx.set_global(Self(false));
        }
    }
}

/// How long the pointer rests before the full-window controls hide.
const IDLE: Duration = Duration::from_secs(2);
/// How long the picture may stop while playing before it counts as buffering.
const STARVED: Duration = Duration::from_millis(700);
/// How long the loading overlay and the buffering spinner take to fade in or out, in seconds.
const FADE: f32 = 0.18;
/// How much of the accent the loading overlay's surface takes.
const ACCENT: f32 = 0.22;
/// How opaque the loading overlay over the cover is, so the cover still shows through.
const VEIL: f32 = 0.7;
/// The room around the buffering spinner inside its soft scrim.
const SCRIM_PAD: f32 = 10.;
/// How far the picture's controls stand in from its corner.
const CONTROLS_INSET: f32 = 8.;

type Size = (Pixels, Pixels);

/// The box the picture is drawn in, and where it is heading.
struct Slot {
    from: Size,
    to: Size,
    now: Size,
    progress: f32,
    /// The state the target was picked for, whose change starts the move.
    enlarged: bool,
    at: Instant,
}

/// The music video, either in the expanded player's cover slot or, as the stage, over the whole
/// window. Only this view repaints at the video's pace, so the rest of the player is laid out
/// once per change rather than once per picture.
pub(crate) struct VideoPicture {
    video: Entity<Video>,
    /// Whether this is the full-window stage rather than the cover slot.
    stage: bool,
    slot: Slot,
    /// The picture on screen. Each new one replaces it in the atlas.
    image: Option<Arc<RenderImage>>,
    /// The track `image` belongs to. Another one playing means loading, not buffering.
    image_id: Option<String>,
    /// The wait before the next look at the picture, while it plays.
    tick: Option<Task<()>>,
    /// How opaque the spinner is, from 0 to 1.
    shade: f32,
    /// How opaque the loading overlay over the cover is, from 0 to 1.
    veil: f32,
    shaded_at: Instant,
    /// When the picture last changed, to tell a stall from a still frame.
    last_frame: Instant,
    /// When a click on the picture last played or paused, and whether it now plays.
    cue: Option<(Instant, bool)>,
    hovered: bool,
    /// When the pointer last moved over the stage.
    moved: Instant,
    /// When this was last drawn, to tell a reopened player from a stalled picture.
    drawn_at: Instant,
    idle: Option<Task<()>>,
}

impl VideoPicture {
    pub(crate) fn new(stage: bool, cx: &mut Context<Self>) -> Self {
        let video = Maple::global(cx).video.clone();
        cx.observe(&video, |_, _, cx| cx.notify()).detach();
        let outputs = Maple::global(cx).outputs.clone();
        cx.observe(&outputs, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<VideoStage>(|_, cx| cx.notify())
            .detach();
        let now = Instant::now();
        let zero = (Pixels::ZERO, Pixels::ZERO);
        Self {
            video,
            stage,
            slot: Slot {
                from: zero,
                to: zero,
                now: zero,
                progress: 1.,
                enlarged: false,
                at: now,
            },
            image: None,
            image_id: None,
            tick: None,
            shade: 1.,
            veil: 1.,
            shaded_at: now,
            last_frame: now,
            cue: None,
            hovered: false,
            moved: now,
            drawn_at: now,
            idle: None,
        }
    }

    /// Moves the slot towards `to` and gives the size it has this frame. Changing `enlarged`
    /// starts a move that eases over a short span, none under reduced motion, while a window
    /// resize follows at once.
    pub(crate) fn resize(
        &mut self,
        to: Size,
        enlarged: bool,
        window: &mut Window,
        cx: &App,
    ) -> Size {
        let slot = &mut self.slot;
        let now = Instant::now();
        let dt = now.duration_since(slot.at).as_secs_f32().min(0.05);
        slot.at = now;
        if slot.now.0 == Pixels::ZERO {
            slot.now = to;
            slot.enlarged = enlarged;
        } else if enlarged != slot.enlarged {
            slot.enlarged = enlarged;
            slot.from = slot.now;
            slot.progress = if cx.reduce_motion() { 1. } else { 0. };
        }
        slot.to = to;
        if slot.progress < 1. {
            slot.progress = (slot.progress + dt / Motion::Base.span().as_secs_f32()).min(1.);
            window.request_animation_frame();
        }
        let k = ease_out_cubic(slot.progress);
        let lerp = |a: Pixels, b: Pixels| a + (b - a) * k;
        slot.now = match slot.progress >= 1. {
            true => to,
            false => (lerp(slot.from.0, to.0), lerp(slot.from.1, to.1)),
        };
        slot.now
    }

    /// Forgets the slot, so the next picture starts at its target.
    pub(crate) fn rest(&mut self) {
        self.slot.now = (Pixels::ZERO, Pixels::ZERO);
    }

    fn wake(&mut self, cx: &mut Context<Self>) {
        self.moved = Instant::now();
        self.idle = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(IDLE).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
        cx.notify();
    }
}

impl Render for VideoPicture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        // Back on screen after a while away: the held picture is not a stall.
        if self.drawn_at.elapsed() > STARVED {
            self.last_frame = Instant::now();
        }
        self.drawn_at = Instant::now();
        // The slot's picture rests while the stage has the video.
        // It keeps its last picture meanwhile, so coming back shows it without loading again.
        let showing = self.video.read(cx).showing();
        if !showing && let Some(old) = self.image.take() {
            let _ = window.drop_image(old);
        }
        if !showing || self.stage != VideoStage::on(cx) {
            return div().into_any_element();
        }
        let picture_id = self.video.read(cx).picture_id().map(str::to_owned);
        if self.image_id != picture_id
            && let Some(old) = self.image.take()
        {
            let _ = window.drop_image(old);
        }
        let (width, height) = self.video.read(cx).size().unwrap_or((16, 9));
        // Until its first picture the slot shows the cover, square, under the loading overlay.
        let shape = match self.image.is_some() {
            true => height as f32 / width.max(1) as f32,
            false => 1.,
        };
        let (room, target) = match self.stage {
            true => {
                let size = window.viewport_size();
                ((size.width, size.height), (size.width, size.height))
            }
            false => (self.slot.now, self.slot.to),
        };
        // The picture is drawn as large as the room allows at its own shape.
        let contain = |(w, h): Size| {
            let w = w.min(h / shape.max(f32::EPSILON));
            (w, w * shape)
        };
        let drawn = contain(room);
        let scale = window.scale_factor();
        let target = contain(target);
        // Decoded at the size it will have once any move is over, the stream's own size caps it.
        let fit = (
            (target.0 * scale).as_f32().ceil() as u32,
            (target.1 * scale).as_f32().ceil() as u32,
        );
        let frame = self.video.update(cx, |video, cx| {
            video.fit(fit.0, fit.1);
            video.next_frame(cx)
        });
        if let Some(frame) = frame
            && let Some(buffer) = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)
        {
            let picture = Arc::new(RenderImage::new(vec![image::Frame::new(buffer)]));
            if let Some(old) = self.image.replace(picture) {
                let _ = window.drop_image(old);
            }
            self.image_id = picture_id;
            self.last_frame = Instant::now();
        }
        let state = Maple::global(cx).playback.read(cx).state().clone();
        let playing = state == PlaybackState::Playing;
        if !playing {
            self.last_frame = Instant::now();
        }
        // Reduced motion keeps the first picture still rather than playing the video, and a
        // pause holds the picture until playback notifies again.
        let still = cx.reduce_motion() && self.image.is_some();
        // A failed or idle video with no picture does not tick, or it would repaint forever.
        let loading_first = self.image.is_none() && state == PlaybackState::Loading;
        if (playing || loading_first) && !still && self.tick.is_none() {
            self.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TICK).await;
                this.update(cx, |this, cx| {
                    this.tick = None;
                    cx.notify();
                })
                .ok();
            }));
        }

        // Loading, seeking and a starved queue all show the spinner. Only loading, before the
        // first picture, lays the accented overlay over the cover; buffering keeps the picture
        // in view with a small scrim behind the spinner.
        let loading = self.image.is_none();
        // The picture follows the sound, so with no output to play on none is coming.
        let silent = Maple::global(cx).outputs.read(cx).failing();
        let waiting = !silent
            && (loading
                || state == PlaybackState::Loading
                || (playing && self.last_frame.elapsed() > STARVED));
        let now = Instant::now();
        let dt = now.duration_since(self.shaded_at).as_secs_f32().min(0.05);
        self.shaded_at = now;
        let reduce = cx.reduce_motion();
        let step = |value: f32, goal: bool| {
            let goal = f32::from(goal);
            match reduce {
                true => goal,
                false if goal > value => (value + dt / FADE).min(goal),
                false => (value - dt / FADE).max(goal),
            }
        };
        self.shade = step(self.shade, waiting);
        let veiled = loading && !silent;
        self.veil = step(self.veil, veiled);
        if self.shade != f32::from(waiting) || self.veil != f32::from(veiled) {
            window.request_animation_frame();
        }
        let veil = {
            let mut base = theme.background;
            base.a = 1.;
            let mut veil = mix(base, theme.primary, ACCENT);
            veil.a = VEIL;
            veil
        };
        let cover = loading
            .then(|| {
                let edge = crate::chrome::expanded::cover_edge(drawn.0, scale);
                Maple::global(cx)
                    .playback
                    .read(cx)
                    .shown_track(cx)
                    .and_then(|track| track.cover)
                    .map(|cover| music::cover::enlarged(&cover, edge))
            })
            .flatten();
        let stage = self.stage;
        let awake = self.hovered && (!stage || self.moved.elapsed() < IDLE);
        let radius = match stage {
            true => Pixels::ZERO,
            false => theme.radius,
        };

        // Concentric with the picture's corner the controls sit in.
        let inner = match stage {
            true => theme.radius,
            false => (radius - px(CONTROLS_INSET)).max(Pixels::ZERO),
        };
        let controls = awake.then(|| {
            let backing = |button: Button| {
                div()
                    .rounded(inner)
                    .bg(theme.overlay)
                    .text_color(theme.overlay_foreground)
                    .child(button)
            };
            let toggle = backing(
                Button::new("video-fullscreen")
                    .ghost()
                    .small()
                    .icon(match stage {
                        true => "icons/minimize.svg",
                        false => "icons/maximize.svg",
                    })
                    .tooltip_above(match stage {
                        true => "video-fullscreen-leave",
                        false => "video-fullscreen",
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                        VideoStage::toggle(cx);
                    }),
            );
            let play = stage.then(|| {
                backing(
                    Button::new("video-play")
                        .ghost()
                        .small()
                        .icon(match playing {
                            true => "icons/pause.svg",
                            false => "icons/play.svg",
                        })
                        .tooltip_above("video-play-pause")
                        .on_click(|_, _, cx| {
                            cx.stop_propagation();
                            Maple::global(cx)
                                .playback
                                .clone()
                                .update(cx, |playback, cx| playback.toggle_play(cx));
                        }),
                )
            });
            div()
                .absolute()
                .right(px(CONTROLS_INSET))
                .bottom(px(CONTROLS_INSET))
                .flex()
                .gap_2()
                .children(play)
                .child(toggle)
        });

        div()
            .id(match stage {
                true => "stage-video",
                false => "expanded-video",
            })
            .role(Role::Image)
            .aria_label(t!("video-picture"))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .when(stage, |this| this.bg(theme.background).occlude())
            .on_hover(cx.listener(|this, hovered, _, cx| {
                this.hovered = *hovered;
                cx.notify();
            }))
            .when(stage, |this| {
                this.on_mouse_move(cx.listener(|this, _, _, cx| this.wake(cx)))
            })
            .child(
                div()
                    .relative()
                    .w(drawn.0)
                    .h(drawn.1)
                    .rounded(radius)
                    .overflow_hidden()
                    .when(loading, |this| {
                        this.child(Artwork::new(cover).size(drawn.0).corner_radius(radius))
                    })
                    .when_some(self.image.clone(), |this, image| {
                        this.child(
                            img(image)
                                .size_full()
                                .rounded(radius)
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    // The overlay covers the frame edge to edge, so it takes the frame's own
                    // radius: the frame's clip is square and would not round it.
                    .when(self.veil > 0., |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .rounded(radius)
                                .bg(veil)
                                .opacity(self.veil),
                        )
                    })
                    .when(self.shade > 0., |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .opacity(self.shade)
                                .child(
                                    div()
                                        .flex()
                                        .text_color(theme.foreground)
                                        .when(!loading, |this| {
                                            this.p(px(SCRIM_PAD))
                                                .rounded_full()
                                                .bg(theme.overlay)
                                                .text_color(theme.overlay_foreground)
                                        })
                                        .child(Spinner::new("video-loading")),
                                ),
                        )
                    })
                    .when(silent, |this| {
                        let label = t!("requirement-audio-output-title");
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .id("video-silent")
                                        .role(Role::Status)
                                        .aria_label(label.clone())
                                        .px_3()
                                        .py_1()
                                        .rounded_full()
                                        .bg(theme.overlay)
                                        .text_color(theme.overlay_foreground)
                                        .text_size(theme.text(Text::Small))
                                        .child(label),
                                ),
                        )
                    })
                    .child(
                        div()
                            .id("video-toggle")
                            .role(Role::Button)
                            .aria_label(t!("video-play-pause"))
                            .absolute()
                            .inset_0()
                            .cursor_pointer()
                            // A double click toggles twice before it toggles fullscreen, so the
                            // play state comes out as it was.
                            .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                                let playback = Maple::global(cx).playback.clone();
                                let playing = playback.update(cx, |playback, cx| {
                                    playback.toggle_play(cx);
                                    playback.wants_playing()
                                });
                                this.cue = Some((Instant::now(), playing));
                                cx.notify();
                                if event.click_count() == 2 {
                                    VideoStage::toggle(cx);
                                }
                            })),
                    )
                    .children(crate::chrome::expanded::cue(self.cue, window, cx))
                    .children(controls),
            )
            .into_any_element()
    }
}

/// The Song | Video switch above the cover, for a track with a linked video. A guest sees it
/// disabled with a lock and what signing in would give, and a track without a video, or a
/// system with no video decoder, shows none.
pub(crate) fn switch(cx: &App) -> Option<impl IntoElement> {
    let theme = cx.theme();
    let video = Maple::global(cx).video.read(cx);
    let (open, locked) = match video.availability(cx) {
        Availability::Unavailable => return None,
        Availability::Locked => (false, true),
        Availability::Available { .. } => (true, false),
    };
    let mode = video.mode();
    let choices = [
        (VideoMode::Song, "video-switch-song"),
        (VideoMode::Video, "video-switch-video"),
    ];
    let bar = TabBar::new("video-switch")
        .name(t!("video-switch-label"))
        .flex_none()
        .items(
            choices
                .into_iter()
                .enumerate()
                .map(|(index, (choice, key))| {
                    Button::new(("video-switch", index))
                        .label(i18n::lookup(key, None))
                        .small()
                        .ghost()
                        .selected(open && choice == mode)
                        .disabled(!open)
                        .on_click(move |_, _, cx| {
                            Maple::global(cx)
                                .video
                                .clone()
                                .update(cx, |video, cx| video.swap_to(choice, cx));
                        })
                }),
        );
    Some(
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .child(bar)
            .when(locked, |this| {
                this.child(
                    div()
                        .id("video-sign-in")
                        .role(Role::Label)
                        .aria_label(t!("video-sign-in"))
                        .flex()
                        .items_center()
                        .gap_1()
                        .text_size(theme.text(Text::Small))
                        .text_color(theme.muted_foreground)
                        .child(
                            svg()
                                .path(icons::path("icons/lock.svg"))
                                .size(theme.text(Text::Small) * LOCK)
                                .flex_none()
                                .text_color(theme.muted_foreground),
                        )
                        .child(t!("video-sign-in")),
                )
            }),
    )
}
