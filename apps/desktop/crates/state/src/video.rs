//! The music video lane, phase 1: whether the current track has a video the listener may
//! watch, and the Song | Video swap. Nothing is decoded or drawn yet, so Video mode plays the
//! music video's sound in place of the song's.

use gpui::{App, Context, Entity, Task};
use music::Counterpart;
use serde::{Deserialize, Serialize};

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
}

impl Default for VideoSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            max_height: VideoHeight::Auto,
            audio_only_on_metered: true,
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
        }
    }

    pub fn mode(&self) -> VideoMode {
        self.mode
    }

    /// What the switch offers for the current track.
    pub fn availability(&self, cx: &App) -> Availability {
        availability(
            self.settings.read(cx).videos().enabled,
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
            playback.play_at(&track, at, cx);
        });
    }

    fn clear(&mut self) {
        self.track_id = None;
        self.pair = None;
        self.mode = VideoMode::Song;
        self.lookup = None;
    }

    /// Looks the pair up when the track changes to one outside it. Nothing is asked while
    /// videos are off, for a local file, or without a provider session.
    fn follow(&mut self, cx: &mut Context<Self>) {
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
                        this.pair = pair;
                    }
                    Err(error) => log::warn!("video: cannot look up the counterpart: {error:#}"),
                }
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
    fn settings_default_to_off_at_720_and_audio_on_metered() {
        let read: VideoSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(read, VideoSettings::default());
        assert!(!read.enabled && read.audio_only_on_metered);
        assert_eq!(read.max_height.lines(), 720);
        let read: VideoSettings = serde_json::from_str(r#"{"max_height":"1080"}"#).unwrap();
        assert_eq!(read.max_height, VideoHeight::P1080);
    }
}
