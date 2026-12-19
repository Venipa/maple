//! The music video lane: whether the current track has a video the listener may watch, the
//! Song | Video swap, and the picture itself while the expanded player shows it. Video mode
//! plays the music video's own sound through the engine as any track; the picture follows the
//! engine's clock beside it and never holds the sound up.

use anyhow::Context as _;
use gpui::{App, Context, Entity, Task};
use music::Counterpart;
use music::video::{Frame, Lane};
use serde::{Deserialize, Serialize};

use crate::toast::{Outcome, Toasts};
use crate::{AppSettings, Io, Playback, Session, SessionEvent, join};

/// How tall a music video streams, the Videos card's resolution cap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum VideoHeight {
    /// Maple's choice, 720 lines.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    #[serde(rename = "480")]
    P480,
    #[serde(rename = "720")]
    P720,
    #[serde(rename = "1080")]
    P1080,
}

impl VideoHeight {
    /// The most lines a stream may have.
    pub fn lines(self) -> u32 {
        match self {
            Self::P480 => 480,
            Self::Auto | Self::P720 => 720,
            Self::P1080 => 1080,
        }
    }
}

/// The Videos card of Settings > Playback. Off by default, since audio comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoSettings {
    pub enabled: bool,
    pub max_height: VideoHeight,
    /// Whether a metered connection keeps to audio even with videos on.
    pub audio_only_on_metered: bool,
    /// Whether the listener last chose Video on the Song | Video switch. It carries over to the
    /// next track that has a video, across restarts; a track without one plays as a song.
    pub prefer_video: bool,
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_height: VideoHeight::Auto,
            audio_only_on_metered: true,
            prefer_video: false,
        }
    }
}

/// Which half of a linked pair the listener chose to play.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VideoMode {
    #[default]
    Song,
    Video,
}

/// Whether the current track offers its video, as the Song | Video switch shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    /// The track has a video, but only an account may watch it: the switch shows disabled with
    /// "Sign in to watch videos".
    Locked,
    /// No video to offer, or videos are off: the switch is hidden.
    Unavailable,
    Available {
        song_id: String,
        video_id: String,
    },
}

/// Follows the current track and finds its linked song or music video.
pub struct Video {
    playback: Entity<Playback>,
    session: Entity<Session>,
    settings: Entity<AppSettings>,
    /// The track the pair was looked up for.
    track_id: Option<String>,
    pair: Option<Counterpart>,
    mode: VideoMode,
    lookup: Option<Task<()>>,
    /// Whether the expanded player is open, the one place the picture is drawn.
    visible: bool,
    /// The id the picture is for, set as soon as it is asked for.
    lane_id: Option<String>,
    lane: Option<Lane>,
    clock: Option<music::Clock>,
    opening: Option<Task<()>>,
    /// The last id whose picture failed, so it is not asked for again in a loop.
    failed: Option<String>,
    /// Whether a failure was already told this session.
    told: bool,
    /// The size the picture is drawn at, in device pixels.
    fit: (u32, u32),
}

impl Video {
    pub fn new(
        playback: Entity<Playback>,
        session: Entity<Session>,
        settings: Entity<AppSettings>,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe(&playback, |this, _, cx| this.follow(cx))
            .detach();
        cx.observe(&settings, |this, _, cx| this.follow(cx))
            .detach();
        cx.subscribe(&session, |this, _, event, cx| {
            if matches!(event, SessionEvent::SignedOut | SessionEvent::WentOffline) {
                this.clear();
                this.sync(cx);
                cx.notify();
            }
        })
        .detach();
        Self {
            playback,
            session,
            settings,
            track_id: None,
            pair: None,
            mode: VideoMode::Song,
            lookup: None,
            visible: false,
            lane_id: None,
            lane: None,
            clock: None,
            opening: None,
            failed: None,
            told: false,
            fit: (0, 0),
        }
    }

    /// Whether this system can show a video at all. Linux has no decoder yet.
    pub fn supported() -> bool {
        music::video::SUPPORTED
    }

    /// Tells the lane whether the expanded player is open. The picture is fetched and decoded
    /// only while it is.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            if let Some(lane) = &self.lane {
                lane.pause(!visible);
            }
            self.sync(cx);
        }
    }

    /// The track the picture is for, so a painter can tell a new video from a stall.
    pub fn picture_id(&self) -> Option<&str> {
        self.lane_id.as_deref()
    }

    /// Whether a picture is playing or on its way, so the cover slot shows it.
    pub fn showing(&self) -> bool {
        self.lane_id.is_some() && self.failed != self.lane_id
    }

    /// The picture's own width and height once the stream is open.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.lane.as_ref().map(|lane| (lane.width, lane.height))
    }

    /// The most the picture is drawn at, in device pixels, so it is decoded no larger.
    pub fn fit(&mut self, width: u32, height: u32) {
        self.fit = (width, height);
        if let Some(lane) = &self.lane {
            lane.fit(width, height);
        }
    }

    /// The picture due now, when a newer one than last time is. The painter keeps the one it
    /// has otherwise, which is how a pause or a stall holds the picture.
    pub fn next_frame(&mut self, cx: &mut Context<Self>) -> Option<Frame> {
        let lane = self.lane.as_ref()?;
        if let Some(why) = lane.failed() {
            let id = self.lane_id.clone();
            self.fail(id, anyhow::anyhow!(why), cx);
            return None;
        }
        let (id, position) = self.clock.as_ref()?.now()?;
        if self.lane_id.as_deref() != Some(id.as_str()) {
            return None;
        }
        lane.frame_at(position)
    }

    pub fn mode(&self) -> VideoMode {
        self.mode
    }

    /// What the switch offers for the current track.
    pub fn availability(&self, cx: &App) -> Availability {
        availability(
            self.settings.read(cx).videos().enabled && Self::supported(),
            self.session.read(cx).authenticated(),
            self.pair.as_ref(),
        )
    }

    /// Plays the half of the current pair `mode` names from where playback is now. Audio only
    /// for now: the picture follows in phase 2.
    pub fn swap_to(&mut self, mode: VideoMode, cx: &mut Context<Self>) {
        let Availability::Available { song_id, video_id } = self.availability(cx) else {
            return;
        };
        let target = match mode {
            VideoMode::Song => song_id,
            VideoMode::Video => video_id,
        };
        self.mode = mode;
        let prefer_video = mode == VideoMode::Video;
        self.settings.update(cx, |settings, cx| {
            let mut videos = settings.videos();
            if videos.prefer_video != prefer_video {
                videos.prefer_video = prefer_video;
                settings.set_videos(videos, cx);
            }
        });
        cx.notify();
        self.playback.update(cx, |playback, cx| {
            let Some(mut track) = playback.track().cloned() else {
                return;
            };
            if track.id.as_deref() == Some(target.as_str()) {
                return;
            }
            // shortcut: the other half keeps the shown title and art until its own length
            // arrives, and a position past its end is left to the engine to end the track.
            let at = playback.live_position();
            track.id = Some(target);
            track.video = prefer_video;
            playback.play_at(&track, at, cx);
        });
    }

    /// Starts or stops the picture to match what is playing and whether it is seen. Only a
    /// video, the video half of a pair or one with no song linked, signed in, on a system with a
    /// decoder, with the expanded player open and, when the listener asked for it, off a metered
    /// connection, gets a picture.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let videos = self.settings.read(cx).videos();
        let (playing, video) = self
            .playback
            .read(cx)
            .track()
            .map_or((None, false), |track| (track.id.clone(), track.video));
        let wanted = playing
            .filter(|id| pictured(id, video, self.pair.as_ref()))
            .filter(|_| videos.enabled && Self::supported())
            .filter(|_| self.session.read(cx).authenticated())
            .filter(|_| !(videos.audio_only_on_metered && crate::metered()));
        // A picture already open for this track outlives the player closing, paused, so
        // reopening shows it at once. Only a new one waits until the player is open.
        if wanted == self.lane_id {
            return;
        }
        let wanted = wanted.filter(|_| self.visible);
        if wanted == self.lane_id {
            return;
        }
        self.lane = None;
        self.clock = None;
        self.opening = None;
        self.lane_id = wanted.clone();
        cx.notify();
        let Some(id) = wanted.filter(|id| self.failed.as_ref() != Some(id)) else {
            return;
        };
        let (Some(client), Some(clock)) = (
            self.session.read(cx).client(),
            self.playback.read(cx).clock(),
        ) else {
            return;
        };
        let lines = videos.max_height.lines();
        let io = Io::global(cx);
        let reader = clock.clone();
        self.opening = Some(cx.spawn(async move |this, cx| {
            let asked = id.clone();
            let opened = join(io.spawn(async move {
                let started = std::time::Instant::now();
                let feed = client
                    .video_stream(&asked, lines)
                    .await?
                    .context("the provider has no video stream")?;
                log::debug!("video: {asked} stream resolved in {:?}", started.elapsed());
                Lane::open(&asked, feed, reader).await
            }))
            .await;
            this.update(cx, |this, cx| {
                if this.lane_id.as_deref() != Some(id.as_str()) {
                    return;
                }
                match opened {
                    Ok(lane) => {
                        let (width, height) = this.fit;
                        lane.fit(width, height);
                        lane.pause(!this.visible);
                        this.lane = Some(lane);
                        this.clock = Some(clock);
                    }
                    Err(error) => this.fail(Some(id), error, cx),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Gives the picture up for `id` and falls back to the cover, saying so once a session.
    fn fail(&mut self, id: Option<String>, error: anyhow::Error, cx: &mut Context<Self>) {
        log::warn!("video: cannot show the picture: {error:#}");
        self.failed = id;
        self.lane = None;
        self.clock = None;
        if !self.told {
            self.told = true;
            Toasts::show(Outcome::Info, "toast-video-failed", cx);
        }
        cx.notify();
    }

    fn clear(&mut self) {
        self.track_id = None;
        self.pair = None;
        self.mode = VideoMode::Song;
        self.lookup = None;
    }

    /// Looks the pair up when the track changes to one outside it, then starts or stops the
    /// picture. Nothing is asked while videos are off, for a local file, or without a provider
    /// session.
    fn follow(&mut self, cx: &mut Context<Self>) {
        self.track_changed(cx);
        self.sync(cx);
    }

    fn track_changed(&mut self, cx: &mut Context<Self>) {
        let id = self
            .playback
            .read(cx)
            .track()
            .and_then(|track| track.id.clone())
            .filter(|id| !music::is_local_id(id))
            .filter(|_| self.settings.read(cx).videos().enabled);
        if id == self.track_id {
            return;
        }
        if let (Some(id), Some(pair)) = (&id, &self.pair)
            && (pair.song_id == *id || pair.video_id == *id)
        {
            self.track_id = Some(id.clone());
            return;
        }
        self.clear();
        self.track_id = id.clone();
        cx.notify();
        let (Some(id), Some(client)) = (id, self.session.read(cx).client()) else {
            return;
        };
        let io = Io::global(cx);
        self.lookup = Some(cx.spawn(async move |this, cx| {
            let asked = id.clone();
            let found = join(io.spawn(async move { client.counterpart(&asked).await })).await;
            this.update(cx, |this, cx| {
                if this.track_id.as_deref() != Some(id.as_str()) {
                    return;
                }
                match found {
                    Ok(pair) => {
                        this.mode = match &pair {
                            Some(pair) if pair.video_id == id => VideoMode::Video,
                            _ => VideoMode::Song,
                        };
                        let carry = this.settings.read(cx).videos().prefer_video
                            && pair.as_ref().is_some_and(|pair| pair.song_id == id);
                        this.pair = pair;
                        // Video mode carries over: a song that has a video swaps to it.
                        if carry {
                            this.swap_to(VideoMode::Video, cx);
                        }
                    }
                    Err(error) => log::warn!("video: cannot look up the counterpart: {error:#}"),
                }
                this.sync(cx);
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The switch's state from whether videos are on, whether an account (not a guest) is signed
/// in, and the pair found for the track.
fn availability(enabled: bool, signed_in: bool, pair: Option<&Counterpart>) -> Availability {
    match (enabled, pair) {
        (false, _) | (_, None) => Availability::Unavailable,
        (true, Some(_)) if !signed_in => Availability::Locked,
        (true, Some(pair)) => Availability::Available {
            song_id: pair.song_id.clone(),
            video_id: pair.video_id.clone(),
        },
    }
}

/// Whether the track playing as `id`, which YouTube Music calls a `video` or not, shows its
/// picture: the video half of its pair, or a video with no song linked, such as a live
/// recording, which has nothing to swap to. A pair still being looked up reads as none, so a
/// video starts its picture at once.
fn pictured(id: &str, video: bool, pair: Option<&Counterpart>) -> bool {
    match pair {
        Some(pair) => pair.video_id == id,
        None => video,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair() -> Counterpart {
        Counterpart {
            song_id: "song1".into(),
            video_id: "omv1".into(),
        }
    }

    #[test]
    fn a_guest_sees_the_video_locked() {
        assert_eq!(
            availability(true, false, Some(&pair())),
            Availability::Locked
        );
    }

    #[test]
    fn no_pair_or_videos_off_hides_the_switch() {
        assert_eq!(availability(true, true, None), Availability::Unavailable);
        assert_eq!(availability(true, false, None), Availability::Unavailable);
        assert_eq!(
            availability(false, true, Some(&pair())),
            Availability::Unavailable
        );
    }

    #[test]
    fn an_account_with_a_pair_may_swap() {
        assert_eq!(
            availability(true, true, Some(&pair())),
            Availability::Available {
                song_id: "song1".into(),
                video_id: "omv1".into(),
            }
        );
    }

    #[test]
    fn only_a_video_shows_its_picture() {
        // the two halves of a pair, whatever the track first said it was
        assert!(pictured("omv1", true, Some(&pair())));
        assert!(!pictured("song1", true, Some(&pair())));
        assert!(!pictured("song1", false, Some(&pair())));
        // a video with no song linked, and a song with no video
        assert!(pictured("live1", true, None));
        assert!(!pictured("song2", false, None));
    }

    #[test]
    fn settings_default_to_off_at_720_and_audio_on_metered() {
        let read: VideoSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(read, VideoSettings::default());
        assert!(!read.enabled && read.audio_only_on_metered);
        assert_eq!(read.max_height.lines(), 720);
        let read: VideoSettings = serde_json::from_str(r#"{"max_height":"1080"}"#).unwrap();
        assert_eq!(read.max_height, VideoHeight::P1080);
    }
}
