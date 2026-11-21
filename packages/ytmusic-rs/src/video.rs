//! A music video's picture, fetched the way the YouTube Music web player fetches it: one
//! bounded `Range` request per DASH segment, with the browser's headers, nothing kept on disk.
//! The caller decides which bytes it wants and when, so only a short stretch ahead of the
//! playhead is ever held, in memory.

use std::sync::{Arc, Weak};
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use bytes::Bytes;

use crate::client::YtMusic;
use crate::models::VideoFormat;
use crate::stream::Refused;

/// How long a request or its body may take before it is asked for again.
const STALL: Duration = Duration::from_secs(8);
/// How many times in a row one range may fail before the stream gives up.
const RETRIES: u32 = 3;
/// The page the web player runs on, which the stream host expects as the origin.
const ORIGIN: &str = "https://music.youtube.com";

/// The url of one video format and how to renew it, handing out byte ranges on request.
pub struct VideoStream {
    http: reqwest::Client,
    url: String,
    agent: &'static str,
    total: Option<u64>,
    /// The entity tag the host gave the file, sent back as `If-Range` so a range can never
    /// come from a different file than the ones before it.
    etag: Option<String>,
    client: Weak<YtMusic>,
    video_id: String,
    itag: u32,
    /// The range the last renewal was made for. A renewed url refused for the same range ends
    /// the stream instead of renewing forever.
    renewed_at: Option<u64>,
}

impl VideoStream {
    pub(crate) fn new(client: &Arc<YtMusic>, video_id: &str, format: &VideoFormat) -> Self {
        Self {
            http: client.http.clone(),
            url: format.url.clone(),
            agent: format.user_agent,
            total: format.content_length,
            etag: None,
            client: Arc::downgrade(client),
            video_id: video_id.to_owned(),
            itag: format.itag,
            renewed_at: None,
        }
    }

    /// The length of the file, when the player answer gave one.
    pub fn total(&self) -> Option<u64> {
        self.total
    }

    /// The bytes `start..=end` of the file. A stalled or broken request is asked again, and a
    /// url the host refuses is renewed once per range through the signed-in client.
    pub async fn range(&mut self, start: u64, end: u64) -> Result<Bytes> {
        let mut failures = 0;
        loop {
            let error = match self.attempt(start, end).await {
                Ok(bytes) => return Ok(bytes),
                Err(error) => error,
            };
            if error.is::<Refused>() && self.renewed_at != Some(start) {
                self.renew(start, error).await?;
                continue;
            }
            failures += 1;
            if failures > RETRIES || error.is::<Refused>() || error.is::<Changed>() {
                return Err(error.context(format!("video range {start}-{end} failed")));
            }
            log::debug!("player: video range {start}-{end} broke, asking again: {error:#}");
        }
    }

    async fn attempt(&mut self, start: u64, end: u64) -> Result<Bytes> {
        let mut request = self
            .http
            .get(&self.url)
            .header("Range", format!("bytes={start}-{end}"))
            .header("User-Agent", self.agent)
            .header("Accept", "*/*")
            .header("Accept-Encoding", "identity")
            .header("Origin", ORIGIN)
            .header("Referer", format!("{ORIGIN}/"));
        if let Some(etag) = &self.etag {
            request = request.header("If-Range", etag);
        }
        let response = tokio::time::timeout(STALL, request.send())
            .await
            .context("the stream host did not answer")?
            .context("cannot reach stream host")?;
        let status = response.status();
        if !status.is_success() {
            bail!(Refused(status));
        }
        // A full answer to a ranged ask means the If-Range validator no longer matches.
        if status != reqwest::StatusCode::PARTIAL_CONTENT {
            bail!(Changed);
        }
        if self.etag.is_none() {
            self.etag = response
                .headers()
                .get(reqwest::header::ETAG)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
        }
        let body = tokio::time::timeout(STALL, response.bytes())
            .await
            .context("the video range stalled")?
            .context("cannot read the video range")?;
        if body.len() as u64 != end - start + 1 && self.total.is_none_or(|total| end < total) {
            bail!(
                "the video range came back {} bytes short",
                end - start + 1 - body.len() as u64
            );
        }
        Ok(body)
    }

    async fn renew(&mut self, start: u64, refused: anyhow::Error) -> Result<()> {
        let Some(client) = self.client.upgrade() else {
            return Err(refused);
        };
        self.renewed_at = Some(start);
        log::debug!(
            "player: video {} was refused at byte {start}, renewing the url",
            self.video_id
        );
        let format = client
            .renewed_video(&self.video_id, self.itag)
            .await
            .map_err(|error| refused.context(format!("cannot renew the url: {error:#}")))?;
        if format.content_length != self.total {
            bail!(
                "the renewed video url for {} is another length",
                self.video_id
            );
        }
        self.url = format.url;
        self.agent = format.user_agent;
        Ok(())
    }
}

/// The host answered a ranged ask with the whole file: it is no longer the same file.
#[derive(Debug)]
struct Changed;

impl std::fmt::Display for Changed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the video file changed on the stream host")
    }
}

impl std::error::Error for Changed {}
