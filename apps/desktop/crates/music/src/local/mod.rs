mod client;
mod id3;
mod index;
mod lyrics;
pub(crate) mod m3u;
mod playback;
mod scan;
mod store;
mod tags;
mod wire;

pub use lyrics::LocalLyrics;
pub(crate) use wire::{id3v2_end, open_sound, path_from_track_id};

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, anyhow};
use async_trait::async_trait;
use storage::{Cache, Database};

use crate::ledger::Ledger;
use crate::{
    Arrival, Capabilities, Catalog, InputSource, MusicApi, MusicProvider, PlaybackFactory,
    PromptSink, ProviderSession, Shape, SignIn, Track, UserProfile,
};

pub struct LocalProvider {
    cache_dir: PathBuf,
    database: Database,
    ledger: Ledger,
    index: index::Index,
}

impl LocalProvider {
    pub fn new(cache_dir: PathBuf, database: Database, ledger: Ledger, cache: Cache) -> Self {
        Self {
            cache_dir,
            database,
            ledger,
            index: index::Index::new(cache),
        }
    }

    async fn scan_paths(&self, paths: Vec<PathBuf>) -> Result<ProviderSession> {
        let cache_dir = self.cache_dir.clone();
        let index = self.index.clone();
        let database = self.database.clone();
        let ledger = self.ledger.clone();
        let client = tokio::task::spawn_blocking(move || {
            // with no folder there is nothing to walk, and the index keeps what it knows
            let scanned = match paths.is_empty() {
                true => scan::Scanned::default(),
                false => scan::scan(&paths, &cache_dir, &index),
            };
            client::LocalClient::new(scanned, database, ledger, index)
        })
        .await
        .context("local scan task panicked")?;

        let api: Arc<dyn MusicApi> = Arc::new(client);
        let playback: Arc<dyn PlaybackFactory> = Arc::new(playback::Factory);

        Ok(ProviderSession {
            profile: UserProfile {
                id: "local".to_owned(),
                display_name: "Local Files".to_owned(),
                avatar: None,
            },
            api,
            playback,
            shape: Shape::Catalog(Catalog::Fixed),
            authenticated: false,
            // Files on disk: favorites are kept here, but nothing suggests a station and
            // nothing counts a play. A song's date is its file's, which says nothing about when
            // it went into a playlist, but a playlist only ever grows at its end.
            capabilities: Capabilities {
                follow_artists: true,
                radio: false,
                dislike: false,
                playcounts: false,
                pins: false,
                playlist_covers: true,
                smart_playlists: false,
                playlist_order: true,
                file_uploads: false,
                keeps: false,
                downloads: false,
                plain_downloads: false,
                qualities: &[],
                download_gap: Duration::ZERO,
                song_arrival: None,
                playlist_arrival: Some(Arrival::OldestFirst),
            },
        })
    }
}

#[async_trait]
impl MusicProvider for LocalProvider {
    fn name(&self) -> &'static str {
        "Local Files"
    }

    fn slug(&self) -> &'static str {
        "local"
    }

    fn forget_scan(&self) {
        self.index.distrust();
    }

    fn playback_factory(&self) -> Option<Arc<dyn PlaybackFactory>> {
        Some(Arc::new(playback::Factory))
    }

    fn track_from_path(&self, path: &Path) -> Option<Track> {
        let mut track = wire::track_from_file(path, None, None, &self.cache_dir)?.track;
        if track.cover.is_none() {
            track.cover = wire::art_beside(path);
        }
        Some(track)
    }

    fn listening_to(&self) -> &'static str {
        "Local Music"
    }

    fn sign_in_options(&self) -> Vec<SignIn> {
        Vec::new()
    }

    fn stored(&self) -> bool {
        false
    }

    async fn restore(&self) -> Result<Option<ProviderSession>> {
        Ok(None)
    }

    async fn sign_in(
        &self,
        method: SignIn,
        _prompt: PromptSink,
        _input: InputSource,
    ) -> Result<ProviderSession> {
        let SignIn::Path(paths) = method else {
            return Err(anyhow!(
                "local files can only be configured with a folder path"
            ));
        };
        self.scan_paths(paths).await
    }

    fn sign_out(&self) {}
}
