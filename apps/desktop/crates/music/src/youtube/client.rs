use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use async_trait::async_trait;
use futures::{StreamExt as _, stream};
use tokio::task::JoinSet;
use ytmusic::YtMusic;

use crate::cover::{self, CoverLimits};
use crate::ledger::{Ledger, weave};
use crate::local::m3u;
use crate::order;
use crate::youtube::{explore, genres, radio, subscriptions, wire};
use crate::{
    Album, AlbumCatalogue, AlbumDetail, Artist, ArtistCatalogue, ArtistProfile, Feed, Fraction,
    Genre, GenreDetail, GenreSection, HomeFeed, MediaKind, Mix, MusicApi, Playlist, PlaylistDetail,
    SUGGESTIONS, SavedArtist, Stretch, Track, UserProfile, escape, is_local_id,
};

const PORTRAIT_LIMIT: usize = 24;
/// Limits concurrent album reads while building an artist's queue.
const ALBUM_READS: usize = 4;
/// YouTube documents no limit for a playlist thumbnail, so this stays near what its own upload
/// sends.
const COVER_LIMITS: CoverLimits = CoverLimits {
    side: 1200,
    bytes: 1024 * 1024,
};
/// How long after a playlist looked shorter than its header says it is read once more.
pub(super) const SECOND_LOOK: Duration = Duration::from_secs(3);
const EPISODES: &str = "SE";
/// The video asked for its streams to find out whether the account is Premium. Any video the
/// music client plays will do, so this is a long-lived, widely available track.
pub(super) const PREMIUM_PROBE: &str = "dQw4w9WgXcQ";

pub struct YouTubeClient {
    pub(super) api: Arc<YtMusic>,
    account: String,
    pub(super) files: Option<Files>,
}

/// How the rows of a playlist come together from what YouTube lists and the remembered order.
pub(super) struct Layout {
    /// What each song YouTube lists is called in the remembered order.
    listed: Vec<String>,
    /// The id of the file each of them is the upload of.
    pub(super) uploads: Vec<Option<String>>,
    /// The rows, in order.
    tracks: Vec<Track>,
    /// How many of the rows are files YouTube does not have.
    files: usize,
}

/// The files Maple keeps in the playlists of one account.
pub(super) struct Files {
    pub(super) ledger: Ledger,
    pub(super) account: String,
}

impl Files {
    /// What the ledger calls a playlist of this account.
    pub(super) fn key(&self, playlist_id: &str) -> String {
        format!("{}{}", self.prefix(), playlist_id.trim_start_matches("VL"))
    }

    /// What the key of every playlist of this account starts with.
    fn prefix(&self) -> String {
        format!("yt:{}:", self.account)
    }

    /// The playlists whose files are uploaded. An account whose name holds a colon can look like
    /// the start of another one, but no playlist id does.
    pub(super) fn uploading(&self) -> Result<Vec<String>> {
        let mut lists = self.ledger.uploading(&self.prefix())?;
        lists.retain(|id| !id.contains(':'));
        Ok(lists)
    }
}

impl YouTubeClient {
    pub fn new(api: Arc<YtMusic>) -> Self {
        Self {
            api,
            account: String::new(),
            files: None,
        }
    }

    pub fn owned_by(mut self, account: impl Into<String>) -> Self {
        self.account = account.into();
        self
    }

    /// Lets the playlists of the account `account` hold files, which stay in `ledger`.
    pub fn with_files(mut self, ledger: Ledger, account: impl Into<String>) -> Self {
        self.files = Some(Files {
            ledger,
            account: account.into(),
        });
        self
    }

    /// The remembered order of a playlist, empty for one without files.
    pub(super) fn order(&self, playlist_id: &str) -> Result<Vec<String>> {
        match &self.files {
            Some(files) => files.ledger.order(&files.key(playlist_id)),
            None => Ok(Vec::new()),
        }
    }

    /// Remembers the order of a playlist, or forgets it when no file is left in it.
    pub(super) fn keep_order(&self, playlist_id: &str, entries: &[String]) -> Result<()> {
        let Some(files) = &self.files else {
            return Ok(());
        };
        let entries = match entries.iter().any(|entry| is_local_id(entry)) {
            true => entries,
            false => &[],
        };
        files.ledger.set_order(&files.key(playlist_id), entries)
    }

    /// A playlist read whole, with its files where `order` puts them.
    async fn whole(&self, playlist_id: &str, order: &[String]) -> Result<PlaylistDetail> {
        let mut detail = self.api.playlist(playlist_id).await?;
        let songs = std::mem::take(&mut detail.tracks);
        let mut detail = wire::playlist_detail(detail);
        self.label(&mut detail.playlist);
        let layout = self.layout(order, songs).await?;
        detail.playlist.track_count += layout.files as u32;
        detail.tracks = layout.tracks;
        Ok(detail)
    }

    /// Lays out the songs YouTube lists and the files `order` remembers. A file whose upload is
    /// listed shows there and not a second time where it stood before.
    pub(super) async fn layout(
        &self,
        order: &[String],
        songs: Vec<ytmusic::Track>,
    ) -> Result<Layout> {
        let listed = entries(&songs);
        let mut tracks: Vec<Track> = self
            .api
            .swap_playable(songs)
            .await
            .into_iter()
            .enumerate()
            .map(|(index, track)| wire::track(track, index as u32))
            .collect();
        let uploads = self.show_files(order, &mut tracks).await?;
        let woven = weave(order, &listed);
        let rows = shown(&woven, &listed, &uploads);
        let held: Vec<String> = rows
            .iter()
            .map(|&at| woven[at].clone())
            .filter(|entry| is_local_id(entry))
            .collect();
        let count = held.len();
        if let Some(files) = self.files.as_ref().filter(|_| count > 0) {
            let mut held = files.ledger.listed(held).await?.into_iter();
            let mut songs = tracks.into_iter();
            tracks = rows
                .into_iter()
                .filter_map(|at| match is_local_id(&woven[at]) {
                    true => held.next(),
                    false => songs.next(),
                })
                .collect();
        }
        Ok(Layout {
            listed,
            uploads,
            tracks,
            files: count,
        })
    }

    /// Shows each song that is the upload of a file as that file, and answers which those are.
    /// A file shows once. Of several with the same sound, one that has a row of its own in
    /// `order` keeps that row. A file that is gone leaves its upload as it is, which streams.
    async fn show_files(
        &self,
        order: &[String],
        songs: &mut [Track],
    ) -> Result<Vec<Option<String>>> {
        let mut shown = vec![None; songs.len()];
        let Some(files) = &self.files else {
            return Ok(shown);
        };
        let listed: HashSet<String> = songs.iter().filter_map(|song| song.id.clone()).collect();
        let mut owners: HashMap<String, Vec<String>> = HashMap::new();
        for upload in files.ledger.uploads(&files.account)? {
            if let Some(video) = upload.video_id.filter(|video| listed.contains(video)) {
                owners.entry(video).or_default().push(upload.track_id);
            }
        }
        if owners.is_empty() {
            return Ok(shown);
        }
        for owners in owners.values_mut() {
            if owners.iter().any(|file| !order.contains(file)) {
                owners.retain(|file| !order.contains(file));
            }
        }
        let mut tracks: HashMap<String, Track> = files
            .ledger
            .listed(owners.values().flatten().cloned().collect())
            .await?
            .into_iter()
            .filter(|track| track.playable)
            .filter_map(|track| Some((track.id.clone()?, track)))
            .collect();
        for (song, shown) in songs.iter_mut().zip(&mut shown) {
            let Some(video) = song.id.clone() else {
                continue;
            };
            let file = owners
                .get(&video)
                .and_then(|owners| owners.iter().find_map(|file| tracks.remove(file)));
            if let Some(file) = file {
                shown.clone_from(&file.id);
                *song = Track {
                    upload: Some(video),
                    ..file
                };
            }
        }
        Ok(shown)
    }

    /// Names the owner of a playlist and says whether its files are uploaded.
    fn label(&self, playlist: &mut Playlist) {
        name_owned_playlist(playlist, &self.account);
        playlist.uploads = self.uploads_files(&playlist.id);
    }

    fn uploads_files(&self, playlist_id: &str) -> bool {
        let playlist_id = playlist_id.trim_start_matches("VL");
        self.files.as_ref().is_some_and(|files| {
            let lists = files.uploading().unwrap_or_else(|error| {
                log::warn!("youtube: {error:#}");
                Vec::new()
            });
            lists.iter().any(|id| id == playlist_id)
        })
    }

    /// The entries of `listed` that show the track, each as its video id and `setVideoId`. A
    /// music video shows as its matching song, so both its own id and the song's name it.
    async fn copies(
        &self,
        listed: &[ytmusic::Track],
        track_id: &str,
    ) -> Result<Vec<(String, String)>> {
        let named = |track: &ytmusic::Track| track.video_id.as_deref() == Some(track_id);
        let videos = listed.iter().filter(|track| track.is_video());
        let swapped: HashSet<String> = self
            .api
            .swap_playable(videos.cloned().collect())
            .await
            .into_iter()
            .filter(named)
            .filter_map(|track| track.set_video_id)
            .collect();
        listed
            .iter()
            .filter(|track| {
                named(track)
                    || track
                        .set_video_id
                        .as_ref()
                        .is_some_and(|entry| swapped.contains(entry))
            })
            .map(|track| Some((track.video_id.clone()?, track.set_video_id.clone()?)))
            .collect::<Option<_>>()
            .context("track cannot be removed from this playlist")
    }

    async fn hydrate_durations(&self, tracks: &mut [ytmusic::Track]) {
        let mut tasks = JoinSet::new();
        for (index, track) in tracks.iter().enumerate() {
            if track.duration.is_some() {
                continue;
            }
            let Some(video_id) = track.video_id.clone() else {
                continue;
            };
            let api = self.api.clone();
            tasks.spawn(async move { (index, api.track_duration(&video_id).await) });
        }
        while let Some(result) = tasks.join_next().await {
            if let Ok((index, Some(duration))) = result {
                tracks[index].duration = Some(duration);
            }
        }
    }
}

#[async_trait]
impl MusicApi for YouTubeClient {
    fn share_url(&self, kind: MediaKind, id: &str) -> Option<String> {
        let id = escape::component(id);
        let url = match kind {
            MediaKind::Track => format!("https://music.youtube.com/watch?v={id}"),
            MediaKind::Album => format!("https://music.youtube.com/browse/{id}"),
            MediaKind::Artist => format!("https://music.youtube.com/channel/{id}"),
            MediaKind::Playlist => format!("https://music.youtube.com/playlist?list={id}"),
        };
        Some(url)
    }

    async fn profile(&self) -> Result<UserProfile> {
        Ok(wire::profile(self.api.profile().await?))
    }

    /// Premium is read from the streams the signed-in music client is offered for one probe
    /// video: YouTube serves the 256 kbps AAC (itag 141) and the Opus 774 streams to Premium
    /// accounts only, and the player already asks for them first. This is the same request a
    /// play makes, so no extra endpoint is involved. UNVERIFIED against a real Premium account:
    /// it follows how the player code treats those itags. Any failure is `None`.
    async fn premium(&self) -> Option<bool> {
        if !self.api.is_authenticated() {
            return None;
        }
        match self.api.offers_premium(PREMIUM_PROBE).await {
            Ok(premium) => Some(premium),
            Err(error) => {
                log::debug!("youtube: cannot tell whether the account is premium: {error:#}");
                None
            }
        }
    }

    async fn artist(&self, artist_id: &str) -> Result<Artist> {
        let mut artist = self.api.artist(artist_id).await?;
        self.hydrate_durations(&mut artist.top_tracks).await;
        Ok(wire::artist(artist))
    }

    /// The whole discography, since the artist page `artist` reads holds only ten albums and
    /// ten singles.
    async fn artist_catalogue(&self, artist_id: &str, _known: &[Track]) -> Result<ArtistCatalogue> {
        let albums = self
            .api
            .discography(artist_id)
            .await
            .with_context(|| format!("cannot load the discography of artist {artist_id}"))?;
        Ok(ArtistCatalogue {
            albums: albums.into_iter().map(wire::album).collect(),
            ..ArtistCatalogue::default()
        })
    }

    /// Starts with YouTube's ranked songs, then adds album tracks newest first.
    /// The ranked playlist is capped by YouTube, so album reads supply the remaining songs.
    async fn artist_tracks(&self, artist_id: &str) -> Result<Vec<Track>> {
        let (artist, albums) =
            tokio::join!(self.api.artist(artist_id), self.api.discography(artist_id));
        let mut artist = artist?;
        self.hydrate_durations(&mut artist.top_tracks).await;
        let mut tracks: Vec<Track> = artist
            .top_tracks
            .into_iter()
            .enumerate()
            .map(|(index, track)| wire::track(track, index as u32))
            .collect();
        let ranked = async {
            match artist.songs {
                Some(songs) => self.playlist_tracks(&songs).await,
                None => Ok(Vec::new()),
            }
        };
        let albums = match albums {
            Ok(albums) => albums,
            Err(error) => {
                log::warn!("youtube: cannot read the discography of {artist_id}: {error:#}");
                artist.albums.into_iter().chain(artist.singles).collect()
            }
        };
        let mut albums: Vec<Album> = albums.into_iter().map(wire::album).collect();
        albums.sort_by(|left, right| right.release_date.cmp(&left.release_date));
        let releases = stream::iter(albums)
            .map(|album| async move { (self.album_tracks(&album.id).await, album.id) })
            .buffered(ALBUM_READS)
            .collect::<Vec<_>>();
        let (ranked, releases) = tokio::join!(ranked, releases);
        match ranked {
            Ok(ranked) => tracks.extend(ranked),
            Err(error) => {
                log::warn!("youtube: cannot read the songs of artist {artist_id}: {error:#}")
            }
        }
        for (read, album) in releases {
            match read {
                Ok(songs) => tracks.extend(songs),
                Err(error) => {
                    log::warn!("youtube: cannot read the album {album}: {error:#}");
                }
            }
        }
        Ok(crate::artist_songs(tracks, artist_id))
    }

    async fn artist_profile(&self, artist_id: &str) -> Result<ArtistProfile> {
        Ok(wire::artist_profile(&self.api.artist(artist_id).await?))
    }

    async fn artist_images(&self, ids: Vec<String>) -> Result<HashMap<String, String>> {
        let mut tasks = JoinSet::new();
        for id in ids.into_iter().take(PORTRAIT_LIMIT) {
            let api = self.api.clone();
            tasks.spawn(async move {
                let artist = api.artist(&id).await.ok()?;
                let image = wire::cover_large(&artist.thumbnails)?;
                Some((id, image))
            });
        }
        let mut images = HashMap::new();
        while let Some(result) = tasks.join_next().await {
            if let Ok(Some((id, image))) = result {
                images.insert(id, image);
            }
        }
        Ok(images)
    }

    async fn saved_tracks(&self) -> Result<Vec<Track>> {
        Ok(self
            .api
            .liked_songs_resolved()
            .await?
            .into_iter()
            .enumerate()
            .map(|(index, track)| wire::track(track, index as u32))
            .collect())
    }

    async fn set_track_saved(&self, track_id: &str, saved: bool) -> Result<()> {
        self.api.rate_track(track_id, saved).await
    }

    async fn set_track_disliked(&self, track_id: &str, disliked: bool) -> Result<()> {
        self.api.dislike_track(track_id, disliked).await
    }

    async fn track(&self, track_id: &str) -> Result<Track> {
        let response = self
            .api
            .player_response(track_id, ytmusic::Client::Music)
            .await?;
        let details = response
            .get("videoDetails")
            .context("player response has no video details")?;
        let title = details
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let author = details
            .get("author")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_string();
        let seconds: u64 = details
            .get("lengthSeconds")
            .and_then(serde_json::Value::as_str)
            .and_then(|length| length.parse().ok())
            .unwrap_or(0);
        let channel = details
            .get("channelId")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let source = ytmusic::Track {
            video_id: Some(track_id.to_string()),
            title,
            artists: vec![ytmusic::ArtistRef {
                name: author,
                id: channel,
                channel: false,
            }],
            album: None,
            duration: Some(Duration::from_secs(seconds)),
            thumbnails: Vec::new(),
            explicit: false,
            available: true,
            kind: ytmusic::TrackKind::Song,
            set_video_id: None,
            liked: None,
            views: None,
        };
        let mut track = wire::track(source, 0);
        track.cover = details
            .get("thumbnail")
            .map(|thumbnail| {
                let thumbs = collect_thumbnails(thumbnail);
                wire::cover(&thumbs)
            })
            .unwrap_or_default();
        Ok(track)
    }

    async fn track_playcount(&self, _track_id: &str) -> Result<Option<u64>> {
        Ok(None)
    }

    async fn playlists(&self) -> Result<Vec<Playlist>> {
        let (library, addable) = tokio::join!(
            self.api.library_playlists(),
            self.api.addable_playlists(PREMIUM_PROBE)
        );
        // a playlist that is not marked collaborative is only left out of "Add to playlist"
        let addable = addable.unwrap_or_else(|error| {
            log::warn!("youtube: cannot read the playlists that take tracks: {error:#}");
            Vec::new()
        });
        Ok(library?
            .into_iter()
            .filter_map(|playlist| library_playlist(playlist, &self.account))
            .map(|playlist| mark_collaborative(playlist, &addable))
            .map(|mut playlist| {
                let order = self.order(&playlist.id).unwrap_or_else(|error| {
                    log::warn!("youtube: cannot count the files of a playlist: {error:#}");
                    Vec::new()
                });
                let files = order.iter().filter(|entry| is_local_id(entry)).count();
                playlist.track_count += files as u32;
                playlist.uploads = self.uploads_files(&playlist.id);
                playlist
            })
            .collect())
    }

    async fn create_playlist(&self, name: &str) -> Result<String> {
        self.api.create_playlist(name).await
    }

    async fn rename_playlist(&self, playlist_id: &str, name: &str) -> Result<()> {
        self.api.rename_playlist(playlist_id, name).await
    }

    async fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        self.api.delete_playlist(playlist_id).await?;
        let forgotten = self
            .keep_order(playlist_id, &[])
            .and_then(|()| match &self.files {
                Some(files) => files.ledger.set_uploading(&files.key(playlist_id), false),
                None => Ok(()),
            });
        if let Err(error) = forgotten {
            log::warn!("youtube: cannot forget the files of a deleted playlist: {error:#}");
        }
        Ok(())
    }

    async fn remove_playlist_from_library(&self, playlist_id: &str) -> Result<()> {
        self.api.rate_playlist(playlist_id, false).await
    }

    async fn add_playlist_to_library(&self, playlist_id: &str) -> Result<()> {
        self.api.rate_playlist(playlist_id, true).await
    }

    async fn set_playlist_public(&self, playlist_id: &str, public: bool) -> Result<()> {
        self.api.set_playlist_privacy(playlist_id, public).await
    }

    async fn set_playlist_cover(&self, playlist_id: &str, image: Option<&[u8]>) -> Result<()> {
        match image {
            Some(image) => {
                let jpeg = cover::square_jpeg(image, COVER_LIMITS)?;
                self.api.set_playlist_thumbnail(playlist_id, jpeg).await
            }
            None => self.api.remove_playlist_thumbnail(playlist_id).await,
        }
    }

    /// YouTube takes its songs first and the files are written down last, so a failure leaves the
    /// files out and never a file without the songs around it.
    async fn add_tracks_to_playlist(&self, playlist_id: &str, tracks: &[Track]) -> Result<()> {
        let mut ids = crate::track_ids(tracks)?;
        if !ids.iter().any(|id| is_local_id(id)) {
            self.api.add_playlist_tracks(playlist_id, &ids).await?;
            return Ok(());
        }
        let files = self
            .files
            .as_ref()
            .context("only a playlist of an account can hold files")?;
        let detail = self.api.playlist(playlist_id).await?;
        let mut order = refreshed(&self.order(playlist_id)?, &detail);
        // a playlist holds a file once, as itself or as its upload
        let uploads = self.layout(&order, detail.tracks).await?.uploads;
        let mut held: HashSet<String> = uploads.into_iter().flatten().collect();
        held.extend(order.iter().filter(|entry| is_local_id(entry)).cloned());
        ids.retain(|id| !is_local_id(id) || held.insert(id.clone()));
        // one that comes from a playlist as an upload goes in as that, so the phone keeps it
        let uploads = files.ledger.uploads(&files.account)?;
        for id in ids.iter_mut().filter(|id| is_local_id(id)) {
            let track = tracks.iter().find(|track| track.id.as_ref() == Some(id));
            if let Some(video) = track.and_then(|track| track.upload.clone())
                && uploads.iter().any(|upload| {
                    upload.track_id == *id && upload.video_id.as_ref() == Some(&video)
                })
            {
                *id = video;
            }
        }
        let songs: Vec<String> = ids.iter().filter(|id| !is_local_id(id)).cloned().collect();
        files.ledger.remember(
            &tracks
                .iter()
                .filter(|track| track.id.as_deref().is_some_and(is_local_id))
                .cloned()
                .collect::<Vec<_>>(),
        )?;
        let mut added = self
            .api
            .add_playlist_tracks(playlist_id, &songs)
            .await?
            .into_iter();
        for id in ids {
            match is_local_id(&id) {
                true => order.push(id),
                false => order.extend(added.next()),
            }
        }
        self.keep_order(playlist_id, &order)
    }

    /// Takes out every copy in one edit, the way the page drops every row of the track. A file
    /// only leaves the remembered order, but the playlist is read all the same: what is written
    /// has to build on what YouTube lists now, and offline nothing changes.
    async fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> Result<usize> {
        let order = self.order(playlist_id)?;
        let mut detail = self.api.playlist(playlist_id).await?;
        if is_local_id(track_id) {
            let mut kept = refreshed(&order, &detail);
            let uploads = self.layout(&order, detail.tracks.clone()).await?.uploads;
            let copies = detail
                .tracks
                .iter()
                .zip(uploads)
                .filter(|(_, file)| file.as_deref() == Some(track_id))
                .map(|(track, _)| Some((track.video_id.clone()?, track.set_video_id.clone()?)))
                .collect::<Option<Vec<_>>>()
                .context("the upload cannot be removed from this playlist")?;
            if copies.is_empty() && !kept.iter().any(|entry| entry == track_id) {
                bail!("file is not in the playlist");
            }
            if !copies.is_empty() {
                self.api
                    .remove_playlist_tracks(playlist_id, &copies)
                    .await?;
            }
            kept.retain(|entry| entry != track_id && !copies.iter().any(|(_, gone)| gone == entry));
            self.keep_order(playlist_id, &kept)?;
            // a file shows once, whatever stands for it
            return Ok(1);
        }
        let mut copies = self.copies(&detail.tracks, track_id).await?;
        if copies.is_empty() && detail.short() {
            tokio::time::sleep(SECOND_LOOK).await;
            detail = self.api.playlist(playlist_id).await?;
            copies = self.copies(&detail.tracks, track_id).await?;
        }
        if copies.is_empty() {
            match detail.short() {
                true => bail!("YouTube lists only a part of the playlist"),
                false => bail!("track is not in the playlist"),
            }
        }
        self.api
            .remove_playlist_tracks(playlist_id, &copies)
            .await?;
        if !order.is_empty() {
            let mut kept = refreshed(&order, &detail);
            kept.retain(|entry| !copies.iter().any(|(_, gone)| gone == entry));
            self.keep_order(playlist_id, &kept)?;
        }
        Ok(copies.len())
    }

    /// YouTube moves its songs first, in as few steps as the new order needs, and the place of
    /// each file is written down once it agreed. A move of a file alone sends no edit.
    async fn reorder_playlist(
        &self,
        playlist_id: &str,
        seen: &[String],
        wanted: &[String],
    ) -> Result<()> {
        let order = self.order(playlist_id)?;
        let detail = self.api.playlist(playlist_id).await?;
        let movable: HashSet<String> = detail
            .tracks
            .iter()
            .filter_map(|track| track.set_video_id.clone())
            .collect();
        let mut woven = refreshed(&order, &detail);
        let layout = self.layout(&order, detail.tracks).await?;
        let listed = layout.listed;
        let rows = shown(&woven, &listed, &layout.uploads);
        let names: Vec<Option<&str>> = layout
            .tracks
            .iter()
            .map(|track| Some(track.id.as_deref().unwrap_or_default()))
            .collect();
        order::confirm(&names, seen)?;

        let steps = order::moves(seen, wanted)?;
        for placement in order::placements(woven.len(), &rows, &steps)? {
            order::move_item(&mut woven, placement.from, placement.to());
        }
        let target: Vec<String> = shown(&woven, &listed, &[])
            .into_iter()
            .map(|at| woven[at].clone())
            .filter(|entry| !is_local_id(entry))
            .collect();
        let mut current = listed;
        let mut edits = Vec::new();
        for (from, to) in order::moves(&current, &target)? {
            order::move_item(&mut current, from, to);
            let successor = current.get(to + 1).cloned();
            if !successor
                .iter()
                .chain([&current[to]])
                .all(|entry| movable.contains(entry))
            {
                bail!("YouTube does not say which entry of the playlist to move");
            }
            edits.push((current[to].clone(), successor));
        }
        if !edits.is_empty() {
            self.api.move_playlist_tracks(playlist_id, &edits).await?;
        }
        self.keep_order(playlist_id, &woven)
    }

    async fn playlist_cover_file(&self, playlist_id: &str) -> Result<Option<PathBuf>> {
        self.cover_file(playlist_id).await
    }

    async fn set_playlist_uploads(&self, playlist_id: &str, on: bool) -> Result<()> {
        self.switch_uploads(playlist_id, on)
    }

    async fn waiting_uploads(&self) -> Result<Vec<(String, Track)>> {
        self.waiting().await
    }

    async fn upload_file(&self, track_id: &str, sent: Fraction) -> Result<()> {
        self.send_file(track_id, &sent).await
    }

    async fn place_upload(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        self.place(playlist_id, track_id).await
    }

    async fn export_playlist(&self, playlist_id: &str, path: &Path) -> Result<()> {
        m3u::save(&self.playlist_tracks(playlist_id).await?, path)
    }

    async fn saved_albums(&self) -> Result<Vec<Album>> {
        Ok(self
            .api
            .library_albums()
            .await?
            .into_iter()
            .map(wire::album)
            .collect())
    }

    async fn set_album_saved(&self, album_id: &str, saved: bool) -> Result<()> {
        let detail = self.api.album(album_id).await?;
        let playlist_id = detail
            .album
            .playlist_id
            .context("album has no audio playlist")?;
        self.api
            .rate_playlist(&playlist_id, saved)
            .await
            .with_context(|| format!("cannot rate the album {album_id} as {playlist_id}"))
    }

    async fn saved_artists(&self) -> Result<Vec<SavedArtist>> {
        subscriptions::saved(&self.api).await
    }

    async fn set_artist_saved(&self, artist_id: &str, saved: bool) -> Result<()> {
        subscriptions::set_saved(&self.api, artist_id, saved).await
    }

    async fn album(&self, album_id: &str) -> Result<AlbumDetail> {
        let mut detail = self.api.album(album_id).await?;
        detail.tracks = self.api.swap_playable(detail.tracks).await;
        Ok(wire::album_detail(detail))
    }

    async fn album_tracks(&self, album_id: &str) -> Result<Vec<Track>> {
        Ok(self.album(album_id).await?.tracks)
    }

    /// The artist's own releases without the album the page is already showing. Similar
    /// artists stay out: the client library reads no similarity off artist pages.
    async fn album_catalogue(
        &self,
        album_id: &str,
        artist_id: Option<&str>,
    ) -> Result<AlbumCatalogue> {
        let Some(artist_id) = artist_id else {
            return Ok(AlbumCatalogue::default());
        };
        let artist = self
            .api
            .artist(artist_id)
            .await
            .with_context(|| format!("cannot load more from artist {artist_id}"))?;
        let also_like = artist
            .albums
            .into_iter()
            .chain(artist.singles)
            .map(wire::album)
            .filter(|album| album.id != album_id)
            .take(SUGGESTIONS)
            .collect();
        Ok(AlbumCatalogue {
            also_like,
            similar: Vec::new(),
        })
    }

    /// The first page, or the whole playlist when it holds files, since a file can stand behind
    /// any song.
    // shortcut: a long playlist with files shows later, weave page by page if that bothers
    async fn playlist(&self, playlist_id: &str) -> Result<PlaylistDetail> {
        let order = self.order(playlist_id)?;
        if !order.is_empty() {
            return self.whole(playlist_id, &order).await;
        }
        let mut detail = self.api.playlist_page(playlist_id).await?;
        detail.tracks = self.api.swap_playable(detail.tracks).await;
        let mut detail = wire::playlist_detail(detail);
        self.label(&mut detail.playlist);
        self.show_files(&[], &mut detail.tracks).await?;
        Ok(detail)
    }

    async fn playlist_continuation(
        &self,
        continuation: &str,
    ) -> Result<(Vec<Track>, Option<String>)> {
        let mut page = self.api.playlist_continuation(continuation).await?;
        page.tracks = self.api.swap_playable(page.tracks).await;
        let (mut tracks, next) = wire::playlist_page(page);
        self.show_files(&[], &mut tracks).await?;
        Ok((tracks, next))
    }

    async fn playlist_tracks(&self, playlist_id: &str) -> Result<Vec<Track>> {
        let order = self.order(playlist_id)?;
        Ok(self.whole(playlist_id, &order).await?.tracks)
    }

    async fn playlist_covers(&self, playlist_id: &str, wanted: usize) -> Result<Vec<String>> {
        let mut tracks = self.api.playlist_page(playlist_id).await?.tracks;
        tracks = self.api.swap_playable(tracks).await;
        let tracks: Vec<Track> = tracks
            .into_iter()
            .enumerate()
            .map(|(index, track)| wire::track(track, index as u32))
            .collect();
        Ok(crate::distinct_covers(&tracks, wanted))
    }

    async fn track_radio(
        &self,
        track_id: &str,
        mix: Option<&Mix>,
        from: Option<&str>,
    ) -> Result<Stretch> {
        radio::station(&self.api, track_id, mix, from).await
    }

    async fn search(&self, query: &str) -> Result<Vec<Track>> {
        Ok(self
            .api
            .search_songs(query)
            .await?
            .into_iter()
            .enumerate()
            .map(|(index, track)| wire::track(track, index as u32))
            .collect())
    }

    async fn search_albums(&self, query: &str) -> Result<Vec<Album>> {
        Ok(self
            .api
            .search_albums(query)
            .await?
            .into_iter()
            .map(wire::album)
            .collect())
    }

    async fn search_artists(&self, query: &str) -> Result<Vec<SavedArtist>> {
        subscriptions::search(&self.api, query).await
    }

    async fn search_playlists(&self, query: &str) -> Result<Vec<Playlist>> {
        Ok(self
            .api
            .search_playlists(query)
            .await?
            .into_iter()
            .map(|playlist| wire::playlist(playlist, false, false))
            .collect())
    }

    async fn home(&self) -> Result<HomeFeed> {
        let mut feed = genres::home(self.api.clone(), self.account.clone(), None);
        let mut whole = HomeFeed::default();
        while let Some(lot) = feed.recv().await {
            whole = lot?;
        }
        Ok(whole)
    }

    async fn home_paged(&self, chip: Option<&str>) -> Result<Feed> {
        Ok(genres::home(
            self.api.clone(),
            self.account.clone(),
            chip.map(str::to_owned),
        ))
    }

    async fn genres(&self) -> Result<Vec<Genre>> {
        genres::genres(&self.api).await
    }

    async fn genre(&self, genre_id: &str) -> Result<GenreDetail> {
        genres::genre(&self.api, genre_id).await
    }

    /// The first cover on the category's own page, since the category buttons carry only a colour.
    async fn genre_cover(&self, genre_id: &str) -> Result<Option<String>> {
        Ok(genres::genre(&self.api, genre_id).await?.cover())
    }

    async fn search_suggestions(&self, query: &str) -> Result<Vec<String>> {
        self.api.search_suggestions(query).await
    }

    async fn explore(&self) -> Result<Vec<GenreSection>> {
        explore::explore(&self.api).await
    }

    async fn new_releases(&self) -> Result<Vec<GenreSection>> {
        explore::new_releases(&self.api).await
    }

    async fn charts(&self) -> Result<Vec<GenreSection>> {
        explore::charts(&self.api).await
    }

    async fn related(&self, track_id: &str) -> Result<Vec<GenreSection>> {
        explore::related(&self.api, track_id).await
    }

    async fn video_stream(
        &self,
        track_id: &str,
        max_height: u32,
    ) -> Result<Option<crate::video::VideoFeed>> {
        let (format, stream) = self.api.open_video(track_id, max_height).await?;
        log::debug!(
            "video: {track_id} itag {} {} {}x{} {} fps {} kbps",
            format.itag,
            format.codec,
            format.width,
            format.height,
            format.fps,
            format.bitrate / 1000
        );
        Ok(Some(crate::video::VideoFeed {
            source: crate::VideoSource {
                url: format.url,
                user_agent: format.user_agent,
                mime: format.mime,
                codec: format.codec,
                width: format.width,
                height: format.height,
                fps: format.fps,
                bitrate: format.bitrate,
                content_length: format.content_length,
                init_range: format.init_range,
                index_range: format.index_range,
            },
            ranges: Box::new(stream),
        }))
    }

    async fn counterpart(&self, track_id: &str) -> Result<Option<crate::Counterpart>> {
        let pair = self.api.counterpart(track_id).await?;
        Ok(pair.map(|pair| crate::Counterpart {
            song_id: pair.song_id,
            video_id: pair.video_id,
        }))
    }

    async fn uploaded_tracks(&self) -> Result<Vec<Track>> {
        explore::uploaded_tracks(&self.api).await
    }

    async fn uploaded_albums(&self) -> Result<Vec<Album>> {
        explore::uploaded_albums(&self.api).await
    }

    async fn uploaded_artists(&self) -> Result<Vec<SavedArtist>> {
        explore::uploaded_artists(&self.api).await
    }
}

/// What each song of a playlist is called in the remembered order: its `setVideoId`, which stays
/// when a music video shows as its song and tells two copies apart, else its video id.
fn entries(tracks: &[ytmusic::Track]) -> Vec<String> {
    tracks
        .iter()
        .map(|track| {
            let entry = track.set_video_id.as_ref().or(track.video_id.as_ref());
            entry.cloned().unwrap_or_default()
        })
        .collect()
}

/// The remembered order as it reads with what YouTube lists now, for a change to build on.
/// Entries YouTube dropped go, unless its header counts more songs than it listed: then the
/// answer may be a broken one, and the files behind the missing songs would lose their place.
pub(super) fn refreshed(order: &[String], detail: &ytmusic::PlaylistDetail) -> Vec<String> {
    let listed = entries(&detail.tracks);
    let woven = weave(order, &listed);
    match detail.short() {
        true => woven,
        false => shown(&woven, &listed, &[])
            .into_iter()
            .map(|at| woven[at].clone())
            .collect(),
    }
}

/// The places in `woven` that make a row of the playlist: what YouTube listed and the files,
/// but for those in `uploads`, which show where their upload is listed.
fn shown(woven: &[String], listed: &[String], uploads: &[Option<String>]) -> Vec<usize> {
    let listed: HashSet<&String> = listed.iter().collect();
    let uploads: HashSet<&String> = uploads.iter().flatten().collect();
    (0..woven.len())
        .filter(|&at| match is_local_id(&woven[at]) {
            true => !uploads.contains(&woven[at]),
            false => listed.contains(&woven[at]),
        })
        .collect()
}

fn collect_thumbnails(node: &serde_json::Value) -> Vec<ytmusic::Thumbnail> {
    node.get("thumbnails")
        .and_then(serde_json::Value::as_array)
        .map(|thumbs| {
            thumbs
                .iter()
                .filter_map(|thumb| {
                    Some(ytmusic::Thumbnail {
                        url: thumb.get("url")?.as_str()?.to_string(),
                        width: thumb.get("width").and_then(serde_json::Value::as_u64)? as u32,
                        height: thumb.get("height").and_then(serde_json::Value::as_u64)? as u32,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// A playlist of the library as Maple lists it: one the user made is theirs by name, and the
/// saved-episodes list YouTube keeps for podcasts is left out. A playlist made before the
/// account had a channel comes back with no author and no delete action, while a playlist
/// saved from someone else always names its author, so a missing author marks it as owned.
pub(crate) fn library_playlist(source: ytmusic::Playlist, account: &str) -> Option<Playlist> {
    if source.id == EPISODES {
        return None;
    }
    let mut playlist = wire::playlist(source, false, false);
    if playlist.owner.is_empty() {
        playlist.owned = true;
        playlist.owner = account.to_owned();
    }

    Some(playlist)
}

/// Marks a playlist of someone else the account may add tracks to as collaborative. `addable`
/// is what YouTube's "Save to playlist" menu lists, which holds the account's own playlists too.
fn mark_collaborative(mut playlist: Playlist, addable: &[String]) -> Playlist {
    playlist.collaborative = !playlist.owned && addable.contains(&playlist.id);
    playlist
}

/// Names an owned playlist after the account, as the library listing does. YouTube leaves the
/// author out of an owned playlist's page, so without this its creator line vanishes once the
/// page loads. A playlist that is not the listener's keeps whatever author the page names.
fn name_owned_playlist(playlist: &mut Playlist, account: &str) {
    if playlist.owned && playlist.owner.is_empty() {
        playlist.owner = account.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use ytmusic::parse;

    use super::*;

    /// A library grid tile the way YouTube Music sends it, with the given subtitle texts and
    /// the icons of its menu actions.
    fn tile(id: &str, subtitle: &[&str], icons: &[&str]) -> Value {
        let runs: Vec<Value> = subtitle
            .iter()
            .map(|text| json!({ "text": text }))
            .collect();
        let items: Vec<Value> = icons
            .iter()
            .map(|icon| json!({ "menuNavigationItemRenderer": { "icon": { "iconType": icon } } }))
            .collect();
        json!({
            "musicTwoRowItemRenderer": {
                "title": { "runs": [{ "text": "plis dije" }] },
                "subtitle": { "runs": runs },
                "navigationEndpoint": { "browseEndpoint": { "browseId": format!("VL{id}") } },
                "menu": { "menuRenderer": { "items": items } },
            }
        })
    }

    fn read(tile: &Value) -> Playlist {
        let source = parse::two_row_playlist(tile).expect("the tile is a playlist");
        library_playlist(source, "Zefanya").expect("the playlist is listed")
    }

    #[test]
    fn a_playlist_made_before_the_channel_is_the_listeners_own() {
        let playlist = read(&tile("PLold", &["18 songs"], &["QUEUE_PLAY_NEXT"]));

        assert!(playlist.owned);
        assert_eq!(playlist.owner, "Zefanya");
        assert_eq!(playlist.track_count, 18);
    }

    #[test]
    fn a_playlist_with_a_delete_action_is_the_listeners_own() {
        let playlist = read(&tile(
            "PLnew",
            &["Zefanya", " • ", "21 songs"],
            &["EDIT", "DELETE"],
        ));

        assert!(playlist.owned);
        assert_eq!(playlist.owner, "Zefanya");
    }

    #[test]
    fn a_saved_playlist_stays_its_authors() {
        let playlist = read(&tile(
            "PLsaved",
            &["Someone Else", " • ", "40 songs"],
            &["QUEUE_PLAY_NEXT"],
        ));

        assert!(!playlist.owned);
        assert_eq!(playlist.owner, "Someone Else");
    }

    #[test]
    fn the_saved_episodes_list_is_left_out() {
        let source = parse::two_row_playlist(&tile(EPISODES, &["Auto playlist"], &[]))
            .expect("the tile is a playlist");

        assert!(library_playlist(source, "Zefanya").is_none());
    }

    /// The page of a playlist as the provider reports it, with the author it names.
    fn page(author: Option<&str>, owned: bool) -> Playlist {
        wire::playlist(
            ytmusic::Playlist {
                id: "PLpage".into(),
                title: "Page".into(),
                author: author.map(str::to_string),
                owned,
                public: None,
                track_count: Some(3),
                thumbnails: Vec::new(),
            },
            owned,
            false,
        )
    }

    #[test]
    fn an_owned_playlist_page_names_the_listener() {
        let mut playlist = page(None, true);
        name_owned_playlist(&mut playlist, "Zefanya");

        assert_eq!(playlist.owner, "Zefanya");
    }

    #[test]
    fn a_saved_playlist_page_keeps_its_author() {
        let mut playlist = page(Some("Someone Else"), false);
        name_owned_playlist(&mut playlist, "Zefanya");

        assert!(!playlist.owned);
        assert_eq!(playlist.owner, "Someone Else");
    }

    #[test]
    fn a_playlist_page_without_a_creator_names_nobody() {
        let mut playlist = page(None, false);
        name_owned_playlist(&mut playlist, "Zefanya");

        assert!(playlist.owner.is_empty());
    }
}
