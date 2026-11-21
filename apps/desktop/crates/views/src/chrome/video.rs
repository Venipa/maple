use std::sync::Arc;
use std::time::Duration;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{App, Context, Entity, ObjectFit, Pixels, RenderImage, Task, Window, div, img, svg};
use i18n::t;
use state::{Availability, Maple, PlaybackState, Video, VideoMode};
use ui::{ActiveTheme as _, Button, TabBar, Text};

/// How large the lock beside a locked switch stands, as a share of the small text size.
const LOCK: f32 = 1.;
/// How often the picture is looked at while it plays. Music videos run at 24 to 30 frames a
/// second, so this never misses a picture and keeps the window from redrawing at the display's
/// own rate.
const TICK: Duration = Duration::from_millis(20);

/// The music video drawn in the expanded player's cover slot, as wide as the slot and as tall
/// as its shape asks. Only this view repaints at the video's pace, so the rest of the player is
/// laid out once per change rather than once per picture.
pub(crate) struct VideoPicture {
    video: Entity<Video>,
    /// The edge of the square slot it is drawn in.
    side: Pixels,
    /// The picture on screen. Each new one replaces it in the atlas.
    image: Option<Arc<RenderImage>>,
    /// The wait before the next look at the picture, while it plays.
    tick: Option<Task<()>>,
}

impl VideoPicture {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let video = Maple::global(cx).video.clone();
        cx.observe(&video, |_, _, cx| cx.notify()).detach();
        Self {
            video,
            side: Pixels::ZERO,
            image: None,
            tick: None,
        }
    }

    pub(crate) fn set_side(&mut self, side: Pixels) {
        self.side = side;
    }

    /// Whether there is a picture to show in place of the cover.
    pub(crate) fn has_picture(&self, cx: &App) -> bool {
        self.image.is_some() && self.video.read(cx).showing()
    }
}

impl Render for VideoPicture {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        if !self.video.read(cx).showing() {
            if let Some(old) = self.image.take() {
                let _ = window.drop_image(old);
            }
            return div().into_any_element();
        }
        let (width, height) = self.video.read(cx).size().unwrap_or((16, 9));
        let shape = height as f32 / width.max(1) as f32;
        let drawn = (self.side, (self.side * shape).min(self.side));
        let scale = window.scale_factor();
        let fit = (
            (drawn.0 * scale).as_f32().ceil() as u32,
            (drawn.1 * scale).as_f32().ceil() as u32,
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
        }
        // Reduced motion keeps the first picture still rather than playing the video, and a
        // pause holds the picture until playback notifies again.
        let playing = *Maple::global(cx).playback.read(cx).state() == PlaybackState::Playing;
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

        div()
            .id("expanded-video")
            .role(Role::Image)
            .aria_label(t!("video-picture"))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .when_some(self.image.clone(), |this, image| {
                this.child(
                    img(image)
                        .w(drawn.0)
                        .h(drawn.1)
                        .rounded(theme.radius)
                        .object_fit(ObjectFit::Cover),
                )
            })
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
