//! The two lyrics services behind the Better Lyrics extension: its own API, which serves the
//! catalogue it has cached as word-timed TTML, and Unison, its crowdsourced and voted sheets.

use std::time::Duration;

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use reqwest::StatusCode;
use serde::Deserialize;

use crate::lyrics::{lrc, ttml};
use crate::{Lyrics, LyricsHit, LyricsProvider, LyricsQuery};

const BETTER_LYRICS: &str = "Better Lyrics";
const UNISON: &str = "Unison";
const LYRICS_API: &str = "https://api.betterlyrics.org/getLyrics";
const UNISON_API: &str = "https://unison.betterlyrics.org/lyrics";
/// Sheets of the Apple and lrc.red catalogues, found by title, artist, album and length.
const CATALOGUE_TRUST: u32 = 150;
/// Sheets people wrote and voted on, tied to a video.
const VOTED_TRUST: u32 = 60;
/// Search results a fallback lookup weighs before it fetches the best sheet.
const CANDIDATES: usize = 5;
const AGENT: &str = concat!(
    "maple/",
    env!("CARGO_PKG_VERSION"),
    " (https://github.com/Venipa/maple)"
);

pub struct BetterLyrics {
    http: reqwest::Client,
}

impl BetterLyrics {
    pub fn new() -> Self {
        Self {
            http: crate::lyrics::http(),
        }
    }
}

impl Default for BetterLyrics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Deserialize)]
struct Sheet {
    #[serde(default)]
    ttml: String,
}

#[async_trait]
impl LyricsProvider for BetterLyrics {
    fn name(&self) -> &'static str {
        BETTER_LYRICS
    }

    async fn search(&self, query: &LyricsQuery) -> Result<Vec<LyricsHit>> {
        // The service keys its cache on all four, so each is sent even when empty.
        let duration = query.duration.as_secs().to_string();
        let params = [
            ("s", query.title.as_str()),
            ("a", query.artist.as_str()),
            ("al", query.album.as_deref().unwrap_or_default()),
            ("d", duration.as_str()),
        ];
        let response = self
            .http
            .get(LYRICS_API)
            .query(&params)
            .header("User-Agent", AGENT)
            .send()
            .await
            .context("cannot reach better lyrics")?;
        match response.status() {
            // Songs it has not cached need a key Maple does not have.
            StatusCode::NOT_FOUND | StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                return Ok(Vec::new());
            }
            status if !status.is_success() => {
                anyhow::bail!("better lyrics answered with status {status}")
            }
            _ => {}
        }
        let sheet: Sheet = response
            .json()
            .await
            .context("cannot read the better lyrics response")?;
        if sheet.ttml.trim().is_empty() {
            return Ok(Vec::new());
        }
        let sheet = ttml::parse(&sheet.ttml)?;
        if sheet.lyrics.is_empty() {
            return Ok(Vec::new());
        }
        let mut hit = crate::lyrics::catalog::hit(BETTER_LYRICS, query, sheet.lyrics);
        hit.trust = CATALOGUE_TRUST;
        hit.writers = sheet.writers;
        Ok(vec![hit])
    }
}

pub struct Unison {
    http: reqwest::Client,
}

impl Unison {
    pub fn new() -> Self {
        Self {
            http: crate::lyrics::http(),
        }
    }

    /// The `data` of a Unison answer, or `None` when it has nothing there.
    async fn get<T: serde::de::DeserializeOwned>(
        &self,
        url: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<T>> {
        let response = self
            .http
            .get(url)
            .query(params)
            .header("User-Agent", AGENT)
            .send()
            .await
            .context("cannot reach unison")?;
        let status = response.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !status.is_success() {
            anyhow::bail!("unison answered with status {status}");
        }
        let answer: Answer<T> = response
            .json()
            .await
            .context("cannot read the unison response")?;
        Ok(answer.data)
    }

    /// The sheet for a track Maple cannot name by video: searched by title and artist, and
    /// fetched only for a result whose details match the track.
    async fn searched(&self, query: &LyricsQuery) -> Result<Option<Entry>> {
        let text = format!("{} {}", query.title, query.artist);
        let found: Vec<Entry> = self
            .get(&format!("{UNISON_API}/search"), &[("q", text.as_str())])
            .await?
            .unwrap_or_default();
        let Some(best) = found
            .into_iter()
            .filter(|entry| !entry.hidden)
            .take(CANDIDATES)
            .find(|entry| crate::lyrics::matched(query, &entry.hit(query, Lyrics::plain(""))))
        else {
            return Ok(None);
        };
        self.get(&format!("{UNISON_API}/{}", best.id), &[]).await
    }
}

impl Default for Unison {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Deserialize)]
struct Answer<T> {
    data: Option<T>,
}

#[derive(Deserialize)]
struct Entry {
    id: u64,
    #[serde(default)]
    song: String,
    #[serde(default)]
    artist: String,
    album: Option<String>,
    duration: Option<u64>,
    #[serde(default)]
    lyrics: String,
    #[serde(default)]
    format: String,
    #[serde(default)]
    hidden: bool,
}

impl Entry {
    fn hit(&self, query: &LyricsQuery, lyrics: Lyrics) -> LyricsHit {
        let or = |own: &str, asked: &str| match own.is_empty() {
            true => asked.to_owned(),
            false => own.to_owned(),
        };
        LyricsHit {
            source: UNISON,
            trust: VOTED_TRUST,
            lyrics,
            instrumental: false,
            title: or(&self.song, &query.title),
            artist: or(&self.artist, &query.artist),
            album: self
                .album
                .clone()
                .filter(|album| !album.is_empty())
                .or_else(|| query.album.clone()),
            duration: self
                .duration
                .filter(|seconds| *seconds > 0)
                .map(Duration::from_secs)
                .or_else(|| (!query.duration.is_zero()).then_some(query.duration)),
            writers: Vec::new(),
        }
    }
}

/// A Unison sheet in the format it was submitted in.
fn sheet(format: &str, text: &str) -> Result<Lyrics> {
    Ok(match format {
        "ttml" => ttml::parse(text)?.lyrics,
        "lrc" => Lyrics::Synced {
            lines: lrc::parse(text).into(),
        },
        _ => Lyrics::plain(text.trim()),
    })
}

#[async_trait]
impl LyricsProvider for Unison {
    fn name(&self) -> &'static str {
        UNISON
    }

    async fn search(&self, query: &LyricsQuery) -> Result<Vec<LyricsHit>> {
        let entry = match query.id_for("youtube") {
            Some(video) => self.get(UNISON_API, &[("v", video)]).await?,
            None => self.searched(query).await?,
        };
        let Some(entry) = entry.filter(|entry| !entry.hidden && !entry.lyrics.trim().is_empty())
        else {
            return Ok(Vec::new());
        };
        let lyrics = sheet(&entry.format, &entry.lyrics)?;
        if lyrics.is_empty() {
            return Ok(Vec::new());
        }
        Ok(vec![entry.hit(query, lyrics)])
    }
}
