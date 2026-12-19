use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};

use crate::client::{NetworkBlocked, YtMusic};
use crate::context::{Client, random_string};
use crate::models::{AudioFormat, VideoFormat};
use crate::stream::AudioStream;
use crate::video::VideoStream;

#[derive(Clone, Copy, Debug)]
pub struct SignInRequired;

impl std::fmt::Display for SignInRequired {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("youtube only serves this track to a signed-in listener")
    }
}

impl std::error::Error for SignInRequired {}

/// The streams only a Premium account is offered: 256 kbps AAC and Opus.
const PREMIUM: [u32; 2] = [141, 774];

/// Raised when the signed-in client's streams hold none of the [`PREMIUM`] itags, so a caller
/// can tell an account without Premium from a request that failed.
#[derive(Clone, Copy, Debug)]
struct NoPremiumStream;

impl std::fmt::Display for NoPremiumStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the account is offered no premium stream")
    }
}

impl std::error::Error for NoPremiumStream {}

/// How many tracks' player answers are kept: the one playing, the next one and a skip or two.
const ANSWERS: usize = 4;
/// How old an answer may be and still open a picture. It covers the song before the one it was
/// asked for, and its urls last about six hours.
const PICTURE_KEEP: Duration = Duration::from_secs(60 * 60);
/// How old an answer may be and still open a track's sound: only one the picture asked for as
/// the same track started, so a track that failed to play is asked about again.
const SOUND_KEEP: Duration = Duration::from_secs(5);

/// The formats of one player answer, still ciphered, and the solver that deciphers them.
type Formats = (Arc<Vec<Value>>, Arc<crate::deobf::Solver>);

/// One track's answer and when it came. The lock is held while it is being asked for, so a
/// second caller waits for that answer instead of sending the same request.
type Slot = Arc<tokio::sync::Mutex<Option<(Instant, Formats)>>>;

/// The signed-in client's player answers by video id, oldest first.
#[derive(Default)]
pub(crate) struct Answers(Mutex<Vec<(String, Slot)>>);

impl Answers {
    /// The place of `video_id`'s answer, now the newest, dropping the oldest past [`ANSWERS`].
    fn slot(&self, video_id: &str) -> Slot {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let slot = match kept.iter().position(|(id, _)| id == video_id) {
            Some(at) => kept.remove(at).1,
            None => Slot::default(),
        };
        kept.push((video_id.to_string(), slot.clone()));
        if kept.len() > ANSWERS {
            kept.remove(0);
        }
        slot
    }
}

/// What an embed page hands its player: the host flags and the visitor they were issued to.
struct EmbedPage {
    flags: String,
    visitor: String,
}

/// Which of a client's deciphered streams to take.
#[derive(Clone, Copy, Debug)]
enum Choice {
    /// Exactly this itag, as when a stream already playing needs a fresh url.
    Itag(u32),
    /// The best of the [`PREMIUM`] streams, and none when the account is offered none.
    Premium,
    /// The best stream at or below this many bits per second, as [`choose`] picks it.
    Within(Option<u32>),
}

#[derive(Clone, Debug)]
pub struct Playability {
    pub status: String,
    pub reason: Option<String>,
}

impl Playability {
    pub fn ok(&self) -> bool {
        self.status == "OK"
    }

    pub fn gated(&self) -> bool {
        self.status == "LOGIN_REQUIRED"
    }
}

impl YtMusic {
    pub async fn player_response(&self, video_id: &str, client: Client) -> Result<Value> {
        let payload = json!({
            "videoId": video_id,
            "racyCheckOk": true,
            "contentCheckOk": true,
            "cpn": random_string(16),
            "playbackContext": {
                "contentPlaybackContext": {
                    "vis": 0,
                    "splay": false,
                    "lactMilliseconds": "-1",
                }
            },
        });
        self.execute_with("player", client, payload, !self.is_cookie_auth())
            .await
    }

    /// `formats` together with what the token on their stream urls is bound to, as
    /// [`stream_binding`](YtMusic::stream_binding) says, worked out side by side since neither
    /// needs the other. `None` when the binding cannot be worked out: the url then goes out
    /// without a token, which is better than one for the wrong identity.
    async fn bound<T>(
        &self,
        video_id: &str,
        formats: impl Future<Output = Result<T>>,
    ) -> Result<(T, Option<String>)> {
        let (found, binding) =
            tokio::try_join!(formats, async { Ok(self.stream_binding(video_id).await) })?;
        if binding.is_none() {
            log::warn!("potoken: no session binding, the stream goes out without a token");
        }
        Ok((found, binding))
    }

    /// The stream to play `video_id` from.
    ///
    /// The guest client is asked first because its urls need no deciphering, then the embedded
    /// player, which YouTube serves without a proof-of-origin token. Each url is checked before a
    /// track commits to it: a player response can name a stream the host then refuses, which is
    /// what an address YouTube has flagged looks like. The signed-in client comes last, since its
    /// url needs a minted token and minting opens a browser page.
    pub async fn best_audio(&self, video_id: &str) -> Result<AudioFormat> {
        let mut refusals = Vec::new();
        let mut blocked = false;
        for client in [Client::VisionOs, Client::Embedded] {
            let found = match client {
                Client::VisionOs => self.guest_audio(video_id, None).await,
                _ => self.embedded_audio(video_id, Choice::Within(None)).await,
            };
            match found {
                Ok(format) => match self.serves(&format).await {
                    true => return Ok(format),
                    false => {
                        refusals.push(format!("the stream host refused the {} url", client.name()))
                    }
                },
                Err(error) => {
                    blocked |= error.is::<NetworkBlocked>();
                    refusals.push(format!("{error:#}"));
                }
            }
        }
        let refused = refusals.join(", ");
        log::debug!("player: the tokenless streams for {video_id} failed ({refused})");
        self.signed_audio(video_id, Choice::Within(None))
            .await
            .map_err(|error| exhausted(error, blocked, &refused))
    }

    /// The best stream to play `video_id` from, already arriving, chosen as
    /// [`open_audio_within`](Self::open_audio_within) chooses with no ceiling.
    ///
    /// Unlike [`best_audio`](Self::best_audio), the first range of the body is what checks the
    /// url rather than a probe of its own, so a track that plays costs no round trip beyond the
    /// download. The stream holds the client weakly, so a url the host stops serving partway
    /// through can be renewed.
    pub async fn open_audio(
        self: &Arc<Self>,
        video_id: &str,
    ) -> Result<(AudioFormat, AudioStream)> {
        self.open_audio_within(video_id, None).await
    }

    /// The stream to play `video_id` from, already arriving, at no more than `ceiling` bits
    /// per second. A track whose every stream is above the ceiling plays its lowest one.
    ///
    /// `None` takes the best there is. For a signed-in session that first asks the signed-in
    /// client for a Premium stream, the 256 kbps one only it offers. Then come the guest client
    /// and the embedded player, which need no proof-of-origin token, and the signed-in client
    /// with a minted token last.
    pub async fn open_audio_within(
        self: &Arc<Self>,
        video_id: &str,
        ceiling: Option<u32>,
    ) -> Result<(AudioFormat, AudioStream)> {
        if ceiling.is_none() && self.is_cookie_auth() {
            match self.open_signed(video_id, Choice::Premium).await {
                Ok(opened) => return Ok(opened),
                Err(error) => {
                    log::debug!("player: no premium stream for {video_id} ({error:#})")
                }
            }
        }
        let mut refusals = Vec::new();
        let mut blocked = false;
        for client in [Client::VisionOs, Client::Embedded] {
            let found = match client {
                Client::VisionOs => self.guest_audio(video_id, ceiling).await,
                _ => self.embedded_audio(video_id, Choice::Within(ceiling)).await,
            };
            let opened = match found {
                Ok(format) => self.open_format(video_id, format, client).await,
                Err(error) => Err(error),
            };
            match opened {
                Ok(opened) => return Ok(opened),
                Err(error) => {
                    log::debug!(
                        "player: the {} stream for {video_id} failed ({error:#})",
                        client.name()
                    );
                    blocked |= error.is::<NetworkBlocked>();
                    refusals.push(format!("{error:#}"));
                }
            }
        }
        let refused = refusals.join(", ");
        self.open_signed(video_id, Choice::Within(ceiling))
            .await
            .map_err(|error| exhausted(error, blocked, &refused))
    }

    /// The signed-in client's stream for `video_id` as `choice` picks it, already arriving.
    async fn open_signed(
        self: &Arc<Self>,
        video_id: &str,
        choice: Choice,
    ) -> Result<(AudioFormat, AudioStream)> {
        let format = self.signed_audio(video_id, choice).await?;
        self.open_format(video_id, format, Client::Music).await
    }

    /// Starts the body of `format`, which `client` handed out, and lets it renew through the
    /// same client.
    async fn open_format(
        self: &Arc<Self>,
        video_id: &str,
        format: AudioFormat,
        client: Client,
    ) -> Result<(AudioFormat, AudioStream)> {
        let stream = AudioStream::open(self.http.clone(), &format)
            .await
            .with_context(|| format!("itag {} is not being served", format.itag))?;
        let stream = stream.renewing(self, video_id, format.itag, client);
        Ok((format, stream))
    }

    /// A fresh url for the `itag` stream of `video_id`, for a stream the host stopped serving
    /// partway through.
    ///
    /// A stream from the embedded player asks it again, since its urls need no token. Any other
    /// stream was most likely refused for its cold start token after its first megabyte, so it
    /// waits for a minted token and asks the signed-in client. It fails when no token arrives in
    /// time or the player no longer offers that itag, since a different file cannot carry on
    /// from the same byte.
    pub(crate) async fn renewed_audio(
        &self,
        video_id: &str,
        itag: u32,
        from: Client,
    ) -> Result<AudioFormat> {
        if from == Client::Embedded {
            return self.embedded_audio(video_id, Choice::Itag(itag)).await;
        }
        let binding = self
            .stream_binding(video_id)
            .await
            .context("no session binding to mint a token for")?;
        let token = self
            .po_tokens
            .await_minted(&binding)
            .await
            .context("no proof-of-origin token was minted in time")?;
        let (chosen, solver) = self.signed_streams(video_id, Choice::Itag(itag)).await?;
        signed(chosen, &solver, &token).await
    }

    /// Whether the stream host will serve this url, asked with the smallest range there is.
    async fn serves(&self, format: &AudioFormat) -> bool {
        match crate::stream::request(&self.http, &format.url, format.user_agent, 0, 0).await {
            Ok(_) => true,
            Err(error) => {
                log::debug!(
                    "player: itag {} is not being served: {error:#}",
                    format.itag
                );
                false
            }
        }
    }

    async fn guest_audio(&self, video_id: &str, ceiling: Option<u32>) -> Result<AudioFormat> {
        let response = self.guest_player(video_id).await?;
        let audio: Vec<AudioFormat> = playable(&response, video_id)?
            .iter()
            .filter_map(|format| audio_format(format, Client::VisionOs))
            .collect();
        log::debug!(
            "player: {} offers {video_id} as {}",
            Client::VisionOs.name(),
            offered(audio.iter().map(|format| (format.itag, format.bitrate)))
        );
        choose(audio, ceiling, |format| (&format.mime, format.bitrate))
            .with_context(|| format!("no direct audio stream for {video_id}"))
    }

    /// The embedded player's stream for `video_id`, asked as a guest. Its urls go out without a
    /// proof-of-origin token, which YouTube does not ask of this client.
    async fn embedded_audio(&self, video_id: &str, choice: Choice) -> Result<AudioFormat> {
        let (chosen, solver) = self
            .ciphered_streams(video_id, Client::Embedded, choice)
            .await?;
        let url = decipher(&solver, &chosen).await?;
        Ok(chosen.into_format(url, Client::Embedded))
    }

    /// Whether the signed-in client is offered a Premium stream (itag 141 or 774) for
    /// `video_id`. `Ok(false)` means YouTube answered with audio streams and none of them is a
    /// Premium one; any failure to ask or read the answer is an `Err`, never a `false`.
    pub async fn offers_premium(&self, video_id: &str) -> Result<bool> {
        match self.signed_streams(video_id, Choice::Premium).await {
            Ok(_) => Ok(true),
            Err(error) if error.is::<NoPremiumStream>() => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// The signed-in client's stream for `video_id` as `choice` picks it. A Premium stream goes
    /// out on a cold start token without asking the minter, because YouTube does not hold
    /// Premium streams to a proof-of-origin token, and a renewal mints one if it turns out to.
    /// Any other stream asks the minter for the token its url needs.
    async fn signed_audio(&self, video_id: &str, choice: Choice) -> Result<AudioFormat> {
        let ((chosen, solver), binding) = self
            .bound(video_id, self.signed_streams(video_id, choice))
            .await?;
        let token = match binding {
            Some(binding) if PREMIUM.contains(&chosen.itag) => crate::potoken::cold_start(&binding),
            Some(binding) => self.po_tokens.token(&binding).await,
            None => String::new(),
        };
        signed(chosen, &solver, &token).await
    }

    /// The signed-in client's stream for `video_id`, chosen as `choice` says, and the solver
    /// that deciphers it.
    async fn signed_streams(
        &self,
        video_id: &str,
        choice: Choice,
    ) -> Result<(Ciphered, Arc<crate::deobf::Solver>)> {
        self.ciphered_streams(video_id, Client::Music, choice).await
    }

    /// Asks `client` for the streams of `video_id` and picks one as `choice` says. The signed-in
    /// client is asked with the session's cookies and the embedded player as a guest. Neither
    /// player request carries a token, as yt-dlp sends none for either client.
    async fn ciphered_streams(
        &self,
        video_id: &str,
        client: Client,
        choice: Choice,
    ) -> Result<(Ciphered, Arc<crate::deobf::Solver>)> {
        let (formats, solver) = match client {
            Client::Music => {
                let keep = match choice {
                    Choice::Itag(_) => Duration::ZERO,
                    Choice::Premium | Choice::Within(_) => SOUND_KEEP,
                };
                self.signed_formats(video_id, keep).await?
            }
            _ => self.adaptive_formats(video_id, client).await?,
        };
        let audio: Vec<Ciphered> = formats
            .iter()
            .filter_map(|format| ciphered(format, "audio/"))
            .collect();
        log::debug!(
            "player: {} offers {video_id} as {}",
            client.name(),
            offered(audio.iter().map(|format| (format.itag, format.bitrate)))
        );
        let chosen = match choice {
            Choice::Itag(itag) => audio
                .into_iter()
                .find(|format| format.itag == itag)
                .with_context(|| format!("itag {itag} is no longer offered for {video_id}"))?,
            Choice::Premium => {
                let premium = audio
                    .into_iter()
                    .filter(|format| PREMIUM.contains(&format.itag))
                    .collect();
                choose(premium, None, |format| (&format.mime, format.bitrate)).ok_or_else(|| {
                    anyhow::Error::new(NoPremiumStream)
                        .context(format!("{} offers no premium stream", client.name()))
                })?
            }
            Choice::Within(ceiling) => {
                choose(audio, ceiling, |format| (&format.mime, format.bitrate))
                    .with_context(|| format!("no addressable audio stream for {video_id}"))?
            }
        };
        Ok((chosen, solver))
    }

    /// The signed-in client's video-only stream for `video_id`, at most `max_height` lines
    /// tall as [`choose_video`] picks it, deciphered and with a proof-of-origin token on its
    /// url exactly like an audio stream. Its sound is the track's audio stream. Only a
    /// signed-in session asks, since that is the one path Maple keeps a token for.
    pub async fn video_format(&self, video_id: &str, max_height: u32) -> Result<VideoFormat> {
        if !self.is_cookie_auth() {
            bail!("video streams are only asked for by a signed-in session");
        }
        let (formats, binding) = self
            .bound(video_id, self.signed_formats(video_id, PICTURE_KEEP))
            .await?;
        // The first picture does not wait on a mint: the stream renews its url if the host
        // wants the real token later on.
        let token = match binding {
            Some(binding) => self.po_tokens.ready(&binding).await,
            None => String::new(),
        };
        signed_video(video_id, formats, VideoChoice::Within(max_height), &token).await
    }

    /// The video-only stream for `video_id` as [`video_format`](Self::video_format) picks it,
    /// ready to hand out byte ranges. Nothing is fetched until the caller asks for a range.
    pub async fn open_video(
        self: &Arc<Self>,
        video_id: &str,
        max_height: u32,
    ) -> Result<(VideoFormat, VideoStream)> {
        let format = self.video_format(video_id, max_height).await?;
        let stream = VideoStream::new(self, video_id, &format);
        Ok((format, stream))
    }

    /// A fresh url for the `itag` video stream of `video_id`, with a minted token, for a
    /// stream the host stopped serving partway through.
    pub(crate) async fn renewed_video(&self, video_id: &str, itag: u32) -> Result<VideoFormat> {
        let binding = self
            .stream_binding(video_id)
            .await
            .context("no session binding to mint a token for")?;
        let token = self
            .po_tokens
            .await_minted(&binding)
            .await
            .context("no proof-of-origin token was minted in time")?;
        let formats = self.signed_formats(video_id, Duration::ZERO).await?;
        signed_video(video_id, formats, VideoChoice::Itag(itag), &token).await
    }

    /// Every adaptive format the signed-in client offers for `video_id`, from an answer no
    /// older than `keep` when there is one. The sound and the picture of a track ask for the
    /// same answer, so whichever comes second costs no request. Zero always asks, which is what
    /// a refused url needs.
    async fn signed_formats(&self, video_id: &str, keep: Duration) -> Result<Formats> {
        let slot = self.answers.slot(video_id);
        let mut held = slot.lock().await;
        if let Some((at, formats)) = held.as_ref()
            && at.elapsed() < keep
            && !formats.1.stale()
        {
            return Ok(formats.clone());
        }
        let formats = self.adaptive_formats(video_id, Client::Music).await?;
        *held = Some((Instant::now(), formats.clone()));
        Ok(formats)
    }

    /// Every adaptive format `client` offers for `video_id`, audio and video, still ciphered,
    /// and the solver that deciphers them.
    async fn adaptive_formats(&self, video_id: &str, client: Client) -> Result<Formats> {
        let solver = self.solver().await?;
        log::debug!(
            "player: asking {} for {video_id}, player {} sts {}",
            client.name(),
            solver.id(),
            solver.sts()
        );
        let mut payload = json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "cpn": random_string(16),
            "playbackContext": {
                "contentPlaybackContext": {
                    "html5Preference": "HTML5_PREF_WANTS",
                    "signatureTimestamp": solver.sts(),
                }
            },
        });
        let mut visitor = None;
        if client == Client::Embedded {
            match self.embed_page(video_id).await {
                Ok(page) => {
                    payload["playbackContext"]["contentPlaybackContext"]["encryptedHostFlags"] =
                        json!(page.flags);
                    visitor = Some(page.visitor);
                }
                Err(error) => log::debug!("player: no host flags for {video_id}: {error:#}"),
            }
        }
        let signed_in = client == Client::Music;
        let response = self
            .execute_visiting("player", client, payload, signed_in, visitor.as_deref())
            .await?;
        let formats = playable(&response, video_id)?.clone();
        Ok((Arc::new(formats), solver))
    }

    async fn guest_player(&self, video_id: &str) -> Result<Value> {
        let response = self.guest_request(video_id, None).await?;
        if playability(&response).status != "LOGIN_REQUIRED" {
            return Ok(response);
        }
        let Some(issued) = response
            .pointer("/responseContext/visitorData")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            return Ok(response);
        };
        log::debug!("player: the stream visitor was refused, priming a fresh one");
        self.adopt_visitor(issued.clone()).await;
        self.guest_request(video_id, Some(&issued)).await
    }

    /// What the embed page of `video_id` hands its player. YouTube refuses an embedded player
    /// request without the page's host flags as an unavailable video. The flags differ from page
    /// to page and only hold for the visitor the page was served to, so every track reads its own
    /// page, as yt-dlp does, and asks as that visitor.
    async fn embed_page(&self, video_id: &str) -> Result<EmbedPage> {
        let page = self
            .http
            .get(format!("https://www.youtube.com/embed/{video_id}?html5=1"))
            .timeout(crate::client::API_TIMEOUT)
            .header("User-Agent", Client::Embedded.user_agent())
            .header("Referer", crate::context::EMBED_URL)
            .send()
            .await
            .context("cannot reach the embed page")?
            .text()
            .await
            .context("cannot read the embed page")?;
        let read = |field: &str| -> Result<String> {
            regex_lite::Regex::new(&format!(r#""{field}"\s*:\s*"([^"]+)""#))?
                .captures(&page)
                .and_then(|found| found.get(1))
                .map(|found| found.as_str().to_string())
                .with_context(|| format!("the embed page carries no {field}"))
        };
        Ok(EmbedPage {
            flags: read("encryptedHostFlags")?,
            visitor: read("VISITOR_DATA")?,
        })
    }

    async fn guest_request(&self, video_id: &str, guest: Option<&str>) -> Result<Value> {
        let payload = json!({
            "videoId": video_id,
            "contentCheckOk": true,
            "racyCheckOk": true,
            "cpn": random_string(16),
            "playbackContext": {
                "contentPlaybackContext": { "html5Preference": "HTML5_PREF_WANTS" }
            },
        });
        self.execute_visiting("player", Client::VisionOs, payload, false, guest)
            .await
    }
}

/// Which video stream to take from a player answer.
#[derive(Clone, Copy)]
enum VideoChoice {
    /// The best H.264 stream at most this many lines tall.
    Within(u32),
    /// The stream with this itag, for a renewal.
    Itag(u32),
}

struct Ciphered {
    itag: u32,
    mime: String,
    codec: String,
    bitrate: u32,
    duration: Option<Duration>,
    content_length: Option<u64>,
    loudness_db: Option<f32>,
    url: String,
    signature: Option<(String, String)>,
    /// The picture of a video format, zero for audio.
    width: u32,
    height: u32,
    fps: u32,
    init_range: Option<(u64, u64)>,
    index_range: Option<(u64, u64)>,
}

impl Ciphered {
    /// The video stream once `url` is the deciphered url, fetched as `client` would.
    fn into_video(self, url: String, client: Client) -> VideoFormat {
        VideoFormat {
            itag: self.itag,
            url,
            mime: self.mime,
            codec: self.codec,
            width: self.width,
            height: self.height,
            fps: self.fps,
            bitrate: self.bitrate,
            content_length: self.content_length,
            init_range: self.init_range,
            index_range: self.index_range,
            user_agent: client.user_agent(),
        }
    }

    /// The playable format once `url` is the deciphered url, fetched as `client` would.
    fn into_format(self, url: String, client: Client) -> AudioFormat {
        AudioFormat {
            itag: self.itag,
            url,
            mime: self.mime,
            codec: self.codec,
            bitrate: self.bitrate,
            duration: self.duration,
            content_length: self.content_length,
            loudness_db: self.loudness_db,
            user_agent: client.user_agent(),
        }
    }
}

/// The signed-in client's playable format for `chosen`, deciphered and with `token` on its url.
async fn signed(
    chosen: Ciphered,
    solver: &crate::deobf::Solver,
    token: &str,
) -> Result<AudioFormat> {
    let url = decipher(solver, &chosen).await?;
    Ok(chosen.into_format(with_pot(&url, token), Client::Music))
}

/// The signed-in client's video stream for `video_id` out of `formats` as `choice` picks it,
/// deciphered and carrying `token`.
async fn signed_video(
    video_id: &str,
    (formats, solver): Formats,
    choice: VideoChoice,
    token: &str,
) -> Result<VideoFormat> {
    let video: Vec<Ciphered> = formats
        .iter()
        .filter_map(|format| ciphered(format, "video/"))
        .collect();
    log::debug!(
        "player: {} offers {video_id} video as {}",
        Client::Music.name(),
        video
            .iter()
            .map(|format| format!("{}:{}p:{}", format.itag, format.height, format.codec))
            .collect::<Vec<_>>()
            .join(" ")
    );
    let chosen = match choice {
        VideoChoice::Itag(itag) => video
            .into_iter()
            .find(|format| format.itag == itag)
            .with_context(|| format!("the player no longer offers video itag {itag}"))?,
        // shortcut: the OS decoders Maple uses take H.264 only, so VP9 is never picked;
        // drop this filter once a VP9-capable (ffmpeg) backend exists.
        VideoChoice::Within(max_height) => choose_video(
            video
                .into_iter()
                .filter(|format| format.codec.starts_with("avc1"))
                .collect(),
            max_height,
            |format| (&format.codec, format.height, format.fps, format.bitrate),
        )
        .with_context(|| format!("no h.264 video stream for {video_id}"))?,
    };
    let url = decipher(&solver, &chosen).await?;
    Ok(chosen.into_video(with_pot(&url, token), Client::Music))
}

/// A format of `kind` (`"audio/"` or `"video/"`) as a player answer lists it, url or cipher.
fn ciphered(format: &Value, kind: &str) -> Option<Ciphered> {
    let mime = format.get("mimeType").and_then(Value::as_str)?;
    if !mime.starts_with(kind) {
        return None;
    }
    let number = |key: &str| format.get(key).and_then(Value::as_u64).unwrap_or(0) as u32;
    let span = |key: &str| {
        let range = format.get(key)?;
        let at = |end: &str| range.get(end)?.as_str()?.parse::<u64>().ok();
        Some((at("start")?, at("end")?))
    };
    let (url, signature) = match format.get("signatureCipher").and_then(Value::as_str) {
        Some(cipher) => {
            let held = reqwest::Url::parse(&format!("https://cipher/?{cipher}")).ok()?;
            let url = param(&held, "url")?;
            let sig = param(&held, "s")?;
            let into = param(&held, "sp").unwrap_or_else(|| "signature".to_string());
            (url, Some((into, sig)))
        }
        None => (format.get("url").and_then(Value::as_str)?.to_string(), None),
    };
    let codec = mime
        .split_once("codecs=\"")
        .map(|(_, tail)| tail.trim_end_matches('"'))
        .unwrap_or_default();
    Some(Ciphered {
        itag: format.get("itag").and_then(Value::as_u64)? as u32,
        mime: mime.to_string(),
        codec: codec.to_string(),
        bitrate: format.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32,
        duration: format
            .get("approxDurationMs")
            .and_then(Value::as_str)
            .and_then(|ms| ms.parse::<u64>().ok())
            .map(Duration::from_millis),
        content_length: format
            .get("contentLength")
            .and_then(Value::as_str)
            .and_then(|length| length.parse().ok()),
        loudness_db: format
            .get("loudnessDb")
            .and_then(Value::as_f64)
            .map(|db| db as f32),
        url,
        signature,
        width: number("width"),
        height: number("height"),
        fps: number("fps"),
        init_range: span("initRange"),
        index_range: span("indexRange"),
    })
}

async fn decipher(solver: &crate::deobf::Solver, format: &Ciphered) -> Result<String> {
    let mut url = reqwest::Url::parse(&format.url).context("the stream url does not parse")?;
    let throttle = param(&url, "n");
    let signature = format.signature.as_ref().map(|(_, sig)| sig.as_str());
    let started = std::time::Instant::now();
    let solved = solver.solve(signature, throttle.as_deref()).await?;
    log::debug!(
        "deobf: itag {} solved in {:?}, signature {} chars, n {} -> {}",
        format.itag,
        started.elapsed(),
        solved.sig.as_deref().map_or(0, str::len),
        throttle.as_deref().unwrap_or("none"),
        solved.n.as_deref().unwrap_or("none")
    );
    let mut changes: Vec<(&str, &str)> = Vec::with_capacity(2);
    if let Some((into, _)) = &format.signature {
        let sig = solved
            .sig
            .as_deref()
            .context("the solver returned no signature")?;
        changes.push((into.as_str(), sig));
    }
    if throttle.is_some() {
        let n = solved
            .n
            .as_deref()
            .context("the solver returned no n parameter")?;
        changes.push(("n", n));
    }
    set_params(&mut url, &changes);
    Ok(url.to_string())
}

/// Adds the proof-of-origin parameter the stream host asks for, leaving a url that already
/// carries one alone. An empty token, or a url that does not parse, is handed back untouched,
/// so a token can never be the reason a stream fails to load.
fn with_pot(url: &str, token: &str) -> String {
    if token.is_empty() {
        return url.to_string();
    }
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        log::warn!("potoken: the stream url does not parse, sending it without a token");
        return url.to_string();
    };
    set_params(&mut parsed, &[("pot", token)]);
    parsed.to_string()
}

fn param(url: &reqwest::Url, key: &str) -> Option<String> {
    url.query_pairs()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.into_owned())
}

fn set_params(url: &mut reqwest::Url, changes: &[(&str, &str)]) {
    let existing: Vec<(String, String)> = url
        .query_pairs()
        .map(|(name, value)| (name.into_owned(), value.into_owned()))
        .collect();
    let mut query = url.query_pairs_mut();
    query.clear();
    for (name, value) in &existing {
        match changes.iter().find(|(key, _)| key == name) {
            Some((_, replacement)) => query.append_pair(name, replacement),
            None => query.append_pair(name, value),
        };
    }
    for (key, value) in changes {
        if !existing.iter().any(|(name, _)| name == key) {
            query.append_pair(key, value);
        }
    }
    query.finish();
}

/// The error to report once the signed-in client failed `last` after the tokenless ones were
/// `refused`. When Google refused the network for any of them, the result is a
/// [`NetworkBlocked`], since that is the one cause the listener can act on.
fn exhausted(last: anyhow::Error, blocked: bool, refused: &str) -> anyhow::Error {
    let failed = format!("the tokenless streams failed too ({refused})");
    match blocked && !last.is::<NetworkBlocked>() {
        true => anyhow::Error::new(NetworkBlocked).context(format!("{last:#}, and {failed}")),
        false => last.context(failed),
    }
}

fn playable<'a>(response: &'a Value, video_id: &str) -> Result<&'a Vec<Value>> {
    let playability = playability(response);
    if !playability.ok() {
        let refused = format!(
            "{} is not playable: {} ({})",
            video_id,
            playability.status,
            playability.reason.as_deref().unwrap_or("no reason")
        );
        return match playability.gated() {
            true => Err(anyhow::Error::new(SignInRequired).context(refused)),
            false => Err(anyhow::anyhow!(refused)),
        };
    }
    match response
        .pointer("/streamingData/adaptiveFormats")
        .and_then(Value::as_array)
    {
        Some(formats) => Ok(formats),
        None => match response
            .pointer("/streamingData/serverAbrStreamingUrl")
            .is_some()
        {
            true => bail!("{video_id} is served over sabr only"),
            false => bail!("{video_id} offers no audio stream"),
        },
    }
}

/// The stream to play out of `formats`, read through `key` as its mime type and bitrate. AAC
/// wins over every other codec when there is any. Among the candidates it takes the highest
/// bitrate at or below `ceiling`, or the lowest of them when all are above it, and simply the
/// highest when there is no ceiling.
fn choose<T>(formats: Vec<T>, ceiling: Option<u32>, key: impl Fn(&T) -> (&str, u32)) -> Option<T> {
    let aac = formats
        .iter()
        .any(|format| key(format).0.starts_with("audio/mp4"));
    let candidates = formats
        .into_iter()
        .filter(|format| !aac || key(format).0.starts_with("audio/mp4"));
    let (within, above): (Vec<T>, Vec<T>) =
        candidates.partition(|format| ceiling.is_none_or(|ceiling| key(format).1 <= ceiling));
    match within.is_empty() {
        true => above.into_iter().min_by_key(|format| key(format).1),
        false => within.into_iter().max_by_key(|format| key(format).1),
    }
}

/// The video stream to show out of `formats`, read through `key` as codec, height, frame rate
/// and bitrate. Only H.264 (`avc1`) and VP9 are candidates, since those are the decoders the
/// video lane carries; AV1 is never chosen. Among the streams at or below `max_height`, H.264
/// wins over VP9, then the tallest, then 30 fps or less, then the higher bitrate. When every
/// stream is taller it takes the shortest one, H.264 first.
fn choose_video<T>(
    formats: Vec<T>,
    max_height: u32,
    key: impl Fn(&T) -> (&str, u32, u32, u32),
) -> Option<T> {
    let vp9 = |format: &T| {
        let codec = key(format).0;
        match codec.starts_with("avc1") {
            true => Some(false),
            false => (codec.starts_with("vp9") || codec.starts_with("vp09")).then_some(true),
        }
    };
    let (within, above): (Vec<T>, Vec<T>) = formats
        .into_iter()
        .filter(|format| vp9(format).is_some())
        .partition(|format| key(format).1 <= max_height);
    match within.is_empty() {
        true => above
            .into_iter()
            .min_by_key(|format| (key(format).1, vp9(format))),
        false => within.into_iter().max_by_key(|format| {
            let (_, height, fps, bitrate) = key(format);
            (vp9(format) == Some(false), height, fps <= 30, bitrate)
        }),
    }
}

/// The streams a player answer offered, as `itag@kbps` pairs for a log line.
fn offered(formats: impl Iterator<Item = (u32, u32)>) -> String {
    formats
        .map(|(itag, bitrate)| format!("{itag}@{}", bitrate / 1000))
        .collect::<Vec<_>>()
        .join(" ")
}

fn playability(response: &Value) -> Playability {
    let status = response
        .get("playabilityStatus")
        .cloned()
        .unwrap_or_default();
    Playability {
        status: status
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("UNKNOWN")
            .to_string(),
        reason: status
            .get("reason")
            .and_then(Value::as_str)
            .map(str::to_string),
    }
}

fn audio_format(format: &Value, client: Client) -> Option<AudioFormat> {
    let mime = format.get("mimeType").and_then(Value::as_str)?;
    if !mime.starts_with("audio/") {
        return None;
    }
    let url = format.get("url").and_then(Value::as_str)?;
    let codec = mime
        .split_once("codecs=\"")
        .map(|(_, tail)| tail.trim_end_matches('"'))
        .unwrap_or_default();
    Some(AudioFormat {
        itag: format.get("itag").and_then(Value::as_u64)? as u32,
        url: url.to_string(),
        mime: mime.to_string(),
        codec: codec.to_string(),
        bitrate: format.get("bitrate").and_then(Value::as_u64).unwrap_or(0) as u32,
        duration: format
            .get("approxDurationMs")
            .and_then(Value::as_str)
            .and_then(|ms| ms.parse::<u64>().ok())
            .map(Duration::from_millis),
        content_length: format
            .get("contentLength")
            .and_then(Value::as_str)
            .and_then(|length| length.parse().ok()),
        loudness_db: format
            .get("loudnessDb")
            .and_then(Value::as_f64)
            .map(|db| db as f32),
        user_agent: client.user_agent(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_shares_one_answer_until_newer_tracks_push_it_out() {
        let answers = Answers::default();
        let first = answers.slot("first");
        answers.slot("second");
        assert!(Arc::ptr_eq(&first, &answers.slot("first")));
        // asked for again just now, so `second` is the oldest and goes before it
        for id in ["third", "fourth", "fifth"] {
            answers.slot(id);
        }
        assert!(Arc::ptr_eq(&first, &answers.slot("first")));
        for id in ["sixth", "seventh", "eighth", "ninth"] {
            answers.slot(id);
        }
        assert!(!Arc::ptr_eq(&first, &answers.slot("first")));
    }

    #[test]
    fn skips_ciphered_formats() {
        let format = json!({
            "itag": 140,
            "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
            "signatureCipher": "s=abc&sp=sig&url=https%3A%2F%2Fx",
            "bitrate": 130000,
        });
        assert!(audio_format(&format, Client::VisionOs).is_none());
    }

    #[test]
    fn parses_direct_format() {
        let format = json!({
            "itag": 140,
            "mimeType": "audio/mp4; codecs=\"mp4a.40.2\"",
            "url": "https://example.com/stream",
            "bitrate": 130000,
            "contentLength": "3200000",
            "approxDurationMs": "185000",
            "loudnessDb": -4.5,
        });
        let parsed = audio_format(&format, Client::VisionOs).unwrap();
        assert_eq!(parsed.itag, 140);
        assert_eq!(parsed.codec, "mp4a.40.2");
        assert_eq!(parsed.duration, Some(Duration::from_secs(185)));
        assert_eq!(parsed.content_length, Some(3_200_000));
    }

    fn video(itag: u32, codec: &str, height: u32, fps: u32) -> Value {
        let container = match codec.starts_with("avc1") {
            true => "mp4",
            false => "webm",
        };
        json!({
            "itag": itag,
            "mimeType": format!("video/{container}; codecs=\"{codec}\""),
            "url": format!("https://example.com/{itag}"),
            "bitrate": height * 2000,
            "width": height * 16 / 9,
            "height": height,
            "fps": fps,
            "contentLength": "4000000",
            "initRange": { "start": "0", "end": "740" },
            "indexRange": { "start": "741", "end": "1500" },
        })
    }

    fn pick(formats: &[Value], max_height: u32) -> Option<u32> {
        let parsed = formats
            .iter()
            .filter_map(|format| ciphered(format, "video/"))
            .collect();
        choose_video(parsed, max_height, |format| {
            (&format.codec, format.height, format.fps, format.bitrate)
        })
        .map(|format| format.itag)
    }

    #[test]
    fn parses_a_video_format_and_leaves_it_out_of_audio() {
        let format = video(136, "avc1.4d401f", 720, 30);
        assert!(ciphered(&format, "audio/").is_none());
        let parsed = ciphered(&format, "video/").unwrap();
        assert_eq!((parsed.width, parsed.height, parsed.fps), (1280, 720, 30));
        assert_eq!(parsed.codec, "avc1.4d401f");
        assert_eq!(parsed.init_range, Some((0, 740)));
        assert_eq!(parsed.index_range, Some((741, 1500)));
        assert_eq!(parsed.content_length, Some(4_000_000));
        let ciphered_video = json!({
            "itag": 137,
            "mimeType": "video/mp4; codecs=\"avc1.640028\"",
            "signatureCipher": "s=abc&sp=sig&url=https%3A%2F%2Fx%2Fv",
            "height": 1080,
        });
        let parsed = ciphered(&ciphered_video, "video/").unwrap();
        assert_eq!(parsed.url, "https://x/v");
        assert_eq!(parsed.signature, Some(("sig".into(), "abc".into())));
    }

    #[test]
    fn chooses_h264_within_the_cap_then_vp9() {
        let ladder = [
            video(134, "avc1.4d401e", 360, 30),
            video(136, "avc1.4d401f", 720, 30),
            video(298, "avc1.4d4020", 720, 60),
            video(137, "avc1.640028", 1080, 30),
            video(247, "vp9", 720, 30),
            video(398, "av01.0.05M.08", 720, 30),
        ];
        assert_eq!(pick(&ladder, 720), Some(136));
        assert_eq!(pick(&ladder, 1080), Some(137));
        assert_eq!(pick(&ladder, 480), Some(134));
        // Every stream taller than the cap: the shortest.
        assert_eq!(pick(&ladder, 240), Some(134));
        let no_h264 = [
            video(247, "vp9", 720, 30),
            video(398, "av01.0.05M.08", 720, 30),
        ];
        assert_eq!(pick(&no_h264, 720), Some(247));
        assert_eq!(pick(&[video(398, "av01.0.05M.08", 720, 30)], 720), None);
    }

    /// Logs what YouTube offers a signed-out listener for a known music video, through the two
    /// tokenless clients Maple asks. Run with
    /// `cargo test -p ytmusic guest_video_formats -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "asks YouTube over the network"]
    async fn guest_video_formats() {
        const MUSIC_VIDEO: &str = "dQw4w9WgXcQ";
        let api = YtMusic::anonymous();
        let list = |formats: &[Value]| {
            formats
                .iter()
                .map(|format| {
                    format!(
                        "{} {} {}p {}",
                        format["itag"],
                        format["mimeType"].as_str().unwrap_or("?"),
                        format["height"].as_u64().unwrap_or(0),
                        match format.get("url") {
                            Some(_) => "url",
                            None => "cipher",
                        }
                    )
                })
                .collect::<Vec<_>>()
                .join("\n  ")
        };
        match api.guest_player(MUSIC_VIDEO).await {
            Ok(response) => match playable(&response, MUSIC_VIDEO) {
                Ok(formats) => println!("visionos:\n  {}", list(formats)),
                Err(error) => println!("visionos: {error:#}"),
            },
            Err(error) => println!("visionos: {error:#}"),
        }
        match api.adaptive_formats(MUSIC_VIDEO, Client::Embedded).await {
            Ok((formats, _)) => println!("embedded:\n  {}", list(&formats)),
            Err(error) => println!("embedded: {error:#}"),
        }
    }

    #[test]
    fn prefers_aac() {
        let formats = vec![
            AudioFormat {
                itag: 251,
                url: "opus".into(),
                mime: "audio/webm; codecs=\"opus\"".into(),
                codec: "opus".into(),
                bitrate: 160_000,
                duration: None,
                content_length: None,
                loudness_db: None,
                user_agent: "",
            },
            AudioFormat {
                itag: 140,
                url: "aac".into(),
                mime: "audio/mp4; codecs=\"mp4a.40.2\"".into(),
                codec: "mp4a.40.2".into(),
                bitrate: 130_000,
                duration: None,
                content_length: None,
                loudness_db: None,
                user_agent: "",
            },
        ];
        assert_eq!(
            choose(formats, None, |format| (&format.mime, format.bitrate))
                .unwrap()
                .itag,
            140
        );
    }
}
