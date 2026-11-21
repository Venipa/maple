use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, Global, ObjectFit, Pixels, RenderImage, Task, Window, div, img, px, svg,
};
use i18n::t;
use state::{Availability, Maple, PlaybackState, Video, VideoMode};
use ui::{ActiveTheme as _, Button, Motion, Spinner, TabBar, Text, ease_out_cubic, mix};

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
/// How long the loading overlay takes to fade in or out, in seconds.
const FADE: f32 = 0.18;
/// How much of the accent the loading overlay's surface takes.
const ACCENT: f32 = 0.22;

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
    /// The wait before the next look at the picture, while it plays.
    tick: Option<Task<()>>,
    /// How opaque the loading overlay is, from 0 to 1.
    shade: f32,
    shaded_at: Instant,
    /// When the picture last changed, to tell a stall from a still frame.
    last_frame: Instant,
    hovered: bool,
    /// When the pointer last moved over the stage.
    moved: Instant,
    idle: Option<Task<()>>,
}

impl VideoPicture {
    pub(crate) fn new(stage: bool, cx: &mut Context<Self>) -> Self {
        let video = Maple::global(cx).video.clone();
        cx.observe(&video, |_, _, cx| cx.notify()).detach();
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
            tick: None,
            shade: 1.,
            shaded_at: now,
            last_frame: now,
            hovered: false,
            moved: now,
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
        // The slot's picture rests while the stage has the video.
        let wanted = self.video.read(cx).showing() && self.stage == VideoStage::on(cx);
        if !wanted {
            if let Some(old) = self.image.take() {
                let _ = window.drop_image(old);
            }
            return div().into_any_element();
        }
        let (width, height) = self.video.read(cx).size().unwrap_or((16, 9));
        let shape = height as f32 / width.max(1) as f32;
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
        if (playing || self.image.is_none()) && !still && self.tick.is_none() {
            self.tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(TICK).await;
                this.update(cx, |this, cx| {
                    this.tick = None;
                    cx.notify();
                })
                .ok();
            }));
        }

        // Loading, seeking and a starved queue all wait behind the same overlay.
        let waiting = self.image.is_none()
            || state == PlaybackState::Loading
            || (playing && self.last_frame.elapsed() > STARVED);
        let goal = f32::from(waiting);
        let now = Instant::now();
        let dt = now.duration_since(self.shaded_at).as_secs_f32().min(0.05);
        self.shaded_at = now;
        self.shade = match cx.reduce_motion() {
            true => goal,
            false if goal > self.shade => (self.shade + dt / FADE).min(goal),
            false => (self.shade - dt / FADE).max(goal),
        };
        if self.shade != goal {
            window.request_animation_frame();
        }
        let veil = {
            let mut base = theme.background;
            base.a = 1.;
            mix(base, theme.primary, ACCENT)
        };
        let stage = self.stage;
        let awake = self.hovered && (!stage || self.moved.elapsed() < IDLE);
        let radius = match stage {
            true => Pixels::ZERO,
            false => theme.radius,
        };

        let controls = awake.then(|| {
            let backing = |inner: Button| {
                div()
                    .rounded(theme.radius)
                    .bg(theme.overlay)
                    .text_color(theme.overlay_foreground)
                    .child(inner)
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
                    .on_click(|_, _, cx| VideoStage::toggle(cx)),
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
                            Maple::global(cx)
                                .playback
                                .clone()
                                .update(cx, |playback, cx| playback.toggle_play(cx));
                        }),
                )
            });
            div()
                .absolute()
                .right(px(8.))
                .bottom(px(8.))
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
                    .when_some(self.image.clone(), |this, image| {
                        this.child(
                            img(image)
                                .size_full()
                                .rounded(radius)
                                .object_fit(ObjectFit::Cover),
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
                                .bg(veil)
                                .opacity(self.shade)
                                .text_color(theme.foreground)
                                .child(Spinner::new("video-loading")),
                        )
                    })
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
