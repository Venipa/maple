//! The listener's own files on their way into the account, so the phone has them too.
//!
//! YouTube answers an upload with nothing that names the song. It is told apart from the uploads
//! that were listed before, by its title and length.

use std::collections::{HashMap, HashSet};
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use anyhow::{Context as _, Result, bail};
use ring::digest::{Context as Hasher, SHA256};
use symphonia::core::errors::Error as SoundError;
use ytmusic::library::LIKED_SONGS;
use ytmusic::{UPLOAD_GRAIN, UploadAnswer};

use crate::ledger::{Upload, UploadState, on_disk};
use crate::local::{id3v2_end, open_sound, path_from_track_id};
use crate::youtube::client::{
    Files, PREMIUM_PROBE, SECOND_LOOK, YouTubeClient, library_playlist, refreshed,
};
use crate::youtube::explore::{self, Uploaded};
use crate::{Fraction, Track, UploadRefused, cover, is_local_id};

/// What YouTube takes of the kinds Maple plays.
const KINDS: [&str; 4] = ["flac", "m4a", "mp3", "ogg"];
/// A song has to be smaller than this.
const LIMIT: u64 = 300 * 1024 * 1024;
/// How much goes out at once.
const PIECE: u64 = 8 * 1024 * 1024;
/// The waits before each look at the uploads for a new one: every 10 seconds, then every minute,
/// for 10 minutes. It took 93 seconds in the one try there was.
const LOOKS: [Duration; 15] = {
    let mut looks = [Duration::from_secs(60); 15];
    let mut at = 0;
    while at < 6 {
        looks[at] = Duration::from_secs(10);
        at += 1;
    }
    looks
};
/// How far the length YouTube lists may be off.
const SAME_LENGTH: Duration = Duration::from_secs(2);
/// More playlists than this may be more than YouTube Music listed, see `YtMusic::library_playlists`.
const MANY_PLAYLISTS: usize = 1000;
/// The longer edge a playlist's cover is fetched at.
const COVER_EDGE: u32 = 1200;

impl YouTubeClient {
    fn account_files(&self) -> Result<&Files> {
        self.files
            .as_ref()
            .context("only an account can take uploads")
    }

    /// Turning it on also gives files another try that were refused before.
    pub(super) fn switch_uploads(&self, playlist_id: &str, on: bool) -> Result<()> {
        let files = self.account_files()?;
        if on {
            let order = self.order(playlist_id)?;
            for upload in files.ledger.uploads(&files.account)? {
                if upload.state == UploadState::Refused && order.contains(&upload.track_id) {
                    files.ledger.drop_upload(&files.account, &upload)?;
                }
            }
        }
        files.ledger.set_uploading(&files.key(playlist_id), on)
    }

    /// The files of the playlists that upload which are not in their place on YouTube yet, and
    /// those whose sound changed since they went up.
    pub(super) async fn waiting(&self) -> Result<Vec<(String, Track)>> {
        let Some(files) = &self.files else {
            return Ok(Vec::new());
        };
        let lists = files.uploading()?;
        if lists.is_empty() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for list in &lists {
            let held = self.order(list)?.into_iter().filter(|id| is_local_id(id));
            found.extend(held.map(|id| (list.clone(), id)));
        }
        let uploads = files.ledger.uploads(&files.account)?;
        let up: HashSet<&String> = uploads
            .iter()
            .filter(|upload| upload.video_id.is_some())
            .map(|upload| &upload.track_id)
            .collect();
        let ids: HashSet<String> = found
            .iter()
            .map(|(_, id)| id)
            .chain(up.iter().copied())
            .cloned()
            .collect();
        let stamps = stamps(ids).await?;
        found.retain(|(_, id)| {
            stamps.get(id).is_some_and(|stamp| {
                !uploads.iter().any(|upload| {
                    upload.track_id == *id
                        && upload.stamp == *stamp
                        && upload.state == UploadState::Refused
                })
            })
        });

        // a file that changed is looked for by its old upload
        let mut old: Vec<(String, HashSet<String>)> = Vec::new();
        for id in up {
            let Some(stamp) = stamps.get(id) else {
                continue;
            };
            let mine = uploads.iter().filter(|upload| upload.track_id == *id);
            let mut listed = mine.filter(|upload| upload.video_id.is_some());
            let settled =
                listed.clone().count() == 1 && listed.any(|upload| upload.stamp == *stamp);
            if !settled {
                match self.outdated(files, id, &stamps).await {
                    Ok(videos) if videos.is_empty() => {}
                    Ok(videos) => old.push((id.clone(), videos)),
                    Err(error) => log::warn!("uploads: cannot read a changed file: {error:#}"),
                }
            }
        }
        // shortcut: read on every call until the file is up, keep the answer if that bothers
        if !old.is_empty() {
            for list in &lists {
                let listed = self.api.playlist(list).await?.tracks;
                for (id, videos) in &old {
                    let pair = (list.clone(), id.clone());
                    let here = listed
                        .iter()
                        .filter_map(|track| track.video_id.as_ref())
                        .any(|video| videos.contains(video));
                    if here && !found.contains(&pair) {
                        found.push(pair);
                    }
                }
            }
        }
        let ids: Vec<String> = found.iter().map(|(_, id)| id.clone()).collect();
        let tracks = files.ledger.known(&ids);
        Ok(found
            .into_iter()
            .map(|(list, _)| list)
            .zip(tracks)
            .collect())
    }

    /// The uploads of a file that hold an older sound than it has now, unless its new one was
    /// refused or another file still has the old one.
    async fn outdated(
        &self,
        files: &Files,
        track_id: &str,
        stamps: &HashMap<String, (i64, i64)>,
    ) -> Result<HashSet<String>> {
        let now = self.sound(files, track_id).await?;
        if now.state == Some(UploadState::Refused) {
            return Ok(HashSet::new());
        }
        let uploads = files.ledger.uploads(&files.account)?;
        Ok(uploads
            .iter()
            .filter(|upload| upload.track_id == track_id && upload.hash != now.hash)
            .filter_map(|upload| upload.video_id.clone())
            .filter(|video| {
                !uploads.iter().any(|upload| {
                    upload.track_id != track_id
                        && upload.video_id.as_ref() == Some(video)
                        && stamps.get(&upload.track_id) == Some(&upload.stamp)
                })
            })
            .collect())
    }

    /// The sound a file has now, and what is known about sending it. A file whose tags alone
    /// changed is the same one, and one whose sound went up from another path is up as well.
    async fn sound(&self, files: &Files, track_id: &str) -> Result<Sound> {
        let path = path_from_track_id(track_id)
            .context("only a file can be uploaded")?
            .to_path_buf();
        let (stamp, uploads) = {
            let path = path.clone();
            let stamp = tokio::task::spawn_blocking(move || stamp(&path))
                .await
                .context("cannot look at the file")??;
            (stamp, files.ledger.uploads(&files.account)?)
        };
        let mine = |upload: &&Upload| upload.track_id == track_id;
        let read = uploads.iter().filter(mine).find(|one| one.stamp == stamp);
        let hash = match read {
            Some(upload) => upload.hash.clone(),
            None => {
                let path = path.clone();
                tokio::task::spawn_blocking(move || hash(&path))
                    .await
                    .context("cannot read the file")??
            }
        };
        // what is known for sure first: this file's own answer, then that the sound is up from
        // another path, and only then that one of them was sent
        let same = || uploads.iter().filter(|upload| upload.hash == hash);
        let known = same()
            .filter(mine)
            .find(|upload| upload.state != UploadState::Sent)
            .or_else(|| same().find(|upload| upload.video_id.is_some()))
            .or_else(|| same().find(mine))
            .or_else(|| same().find(|upload| upload.state == UploadState::Sent));
        let Some(known) = known else {
            return Ok(Sound {
                path,
                stamp,
                hash,
                state: None,
                video_id: None,
                known: None,
            });
        };
        let upload = Upload {
            track_id: track_id.to_owned(),
            stamp,
            ..known.clone()
        };
        files.ledger.keep_upload(&files.account, &upload)?;
        Ok(Sound {
            path,
            stamp,
            hash,
            state: Some(upload.state),
            video_id: upload.video_id,
            known: upload.known,
        })
    }

    /// Sends a file and waits until the account lists it. That it may have arrived is written
    /// down before the last piece goes out, so nothing that ends this sends it a second time.
    pub(super) async fn send_file(&self, track_id: &str, sent: &Fraction) -> Result<()> {
        let files = self.account_files()?;
        let now = self.sound(files, track_id).await?;
        let mut upload = Upload {
            track_id: track_id.to_owned(),
            hash: now.hash,
            stamp: now.stamp,
            state: now.state.unwrap_or(UploadState::Sent),
            video_id: now.video_id,
            known: now.known,
        };
        match now.state {
            Some(UploadState::Up | UploadState::Found) => return Ok(()),
            Some(UploadState::Refused) => return Err(UploadRefused.into()),
            Some(UploadState::Sent) => {
                sent.set(1.0);
                if self.look(files, &mut upload, Duration::ZERO).await? {
                    return Ok(());
                }
                log::warn!("uploads: YouTube never listed a file that was sent, giving it up");
                upload.state = UploadState::Refused;
                upload.known = None;
                files.ledger.keep_upload(&files.account, &upload)?;
                return Err(UploadRefused.into());
            }
            None => {}
        }

        let before = explore::uploads(&self.api).await?;
        upload.known = Some(before.into_iter().filter_map(|one| one.track.id).collect());
        if let Err(error) = self.send(files, &now.path, &mut upload, sent).await {
            let Some(UploadAnswer(status)) = error.downcast_ref() else {
                return Err(error);
            };
            // a sign-in, a timeout and too many requests say nothing about the file
            if !(400..500).contains(status) || [401, 403, 408, 429].contains(status) {
                return Err(error);
            }
            log::warn!("uploads: YouTube does not take a file: {error:#}");
            upload.state = UploadState::Refused;
            upload.known = None;
            files.ledger.keep_upload(&files.account, &upload)?;
            return Err(UploadRefused.into());
        }
        if self.look(files, &mut upload, LOOKS[0]).await? {
            return Ok(());
        }
        log::warn!("uploads: YouTube does not list a file that was sent, looking again next time");
        Err(UploadRefused.into())
    }

    /// Sends the file in pieces. The last one is kept small, since a connection that breaks
    /// during it leaves open whether the file arrived.
    async fn send(
        &self,
        files: &Files,
        path: &Path,
        upload: &mut Upload,
        sent: &Fraction,
    ) -> Result<()> {
        let name = path
            .file_name()
            .context("a file without a name")?
            .to_string_lossy();
        let length = upload.stamp.0 as u64;
        let grain = UPLOAD_GRAIN as u64;
        let tail = (length - 1) / grain * grain;
        let target = self.api.start_song_upload(&name, length).await?;
        sent.set(0.0);
        let mut at = 0;
        while at < tail {
            let size = PIECE.min(tail - at);
            let piece = piece(path, at, size).await?;
            self.api.send_piece(&target, at, piece, false).await?;
            at += size;
            sent.set(at as f32 / length as f32);
        }
        let last = piece(path, at, length - at).await?;
        let checked = path.to_path_buf();
        let stamp = tokio::task::spawn_blocking(move || stamp(&checked))
            .await
            .context("cannot look at the file")??;
        if stamp != upload.stamp {
            bail!("the file changed while it was sent");
        }
        files.ledger.keep_upload(&files.account, upload)?;
        let answer = self.api.send_piece(&target, at, last, true).await;
        sent.set(1.0);
        let Err(error) = answer else {
            return Ok(());
        };
        match error.downcast_ref() {
            // YouTube has this sound already
            Some(UploadAnswer(409)) => {
                upload.known = None;
                files.ledger.keep_upload(&files.account, upload)
            }
            Some(UploadAnswer(400..500)) => {
                files.ledger.drop_upload(&files.account, upload)?;
                Err(error)
            }
            _ => {
                log::warn!(
                    "uploads: the end of an upload got no answer, looking for it: {error:#}"
                );
                Ok(())
            }
        }
    }

    /// Looks at the uploads until `upload` is among them, the first time after `wait`, and writes
    /// its id down. Answers whether it came. More than one that fits is none, since a wrong one
    /// would take the file's place.
    async fn look(&self, files: &Files, upload: &mut Upload, wait: Duration) -> Result<bool> {
        let file = files
            .ledger
            .known(std::slice::from_ref(&upload.track_id))
            .pop()
            .context("the file is not known")?;
        for wait in [wait].iter().chain(&LOOKS[1..]) {
            tokio::time::sleep(*wait).await;
            let taken: HashSet<String> = files
                .ledger
                .uploads(&files.account)?
                .into_iter()
                .filter_map(|upload| upload.video_id)
                .collect();
            let listed = explore::uploads(&self.api).await?;
            let mut fitting = listed.iter().filter_map(|one| {
                let video = one.track.id.as_ref()?;
                let fits = match &upload.known {
                    Some(known) => !known.contains(video),
                    None => same_text(&file.artists, &one.track.artists),
                };
                (fits && !taken.contains(video) && same_song(&file, one)).then_some(video)
            });
            if let (Some(video), None) = (fitting.next(), fitting.next()) {
                upload.video_id = Some(video.clone());
                upload.state = match upload.known.take() {
                    Some(_) => UploadState::Up,
                    None => UploadState::Found,
                };
                files.ledger.keep_upload(&files.account, upload)?;
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Puts the upload of a file where the file stands in the playlist. When it is the upload of
    /// a file that was replaced, it also takes the place of the old one everywhere.
    pub(super) async fn place(&self, playlist_id: &str, track_id: &str) -> Result<()> {
        let files = self.account_files()?;
        let video = self
            .sound(files, track_id)
            .await?
            .video_id
            .context("the file is not uploaded yet")?;
        self.put(files, playlist_id, track_id, &video).await?;

        let uploads = files.ledger.uploads(&files.account)?;
        let old = uploads.iter().filter(|upload| {
            upload.track_id == track_id && upload.video_id.as_ref().is_some_and(|old| *old != video)
        });
        for old in old {
            self.retire(files, old, &video, &uploads).await?;
        }
        Ok(())
    }

    /// Adds `video` to the playlist unless it is there for this file, moves it to the file's
    /// place and lets it stand for the file in the remembered order, which is written last.
    async fn put(
        &self,
        files: &Files,
        playlist_id: &str,
        track_id: &str,
        video: &str,
    ) -> Result<()> {
        let order = self.order(playlist_id)?;
        // taken out in the meantime, or in its place already
        if !order.iter().any(|entry| entry == track_id) {
            return Ok(());
        }
        let detail = self.api.playlist(playlist_id).await?;
        let mut woven = refreshed(&order, &detail);
        let movable: HashSet<String> = detail
            .tracks
            .iter()
            .filter_map(|track| track.set_video_id.clone())
            .collect();
        let shown = self.layout(&order, detail.tracks.clone()).await?.uploads;
        let listed = detail.tracks.iter().zip(shown).find(|(track, file)| {
            file.as_deref() == Some(track_id) && track.video_id.as_deref() == Some(video)
        });
        let (entry, added) = match listed {
            Some((track, _)) => (
                track
                    .set_video_id
                    .clone()
                    .context("YouTube does not name the entry of an upload")?,
                false,
            ),
            None => (self.add(files, playlist_id, video).await?, true),
        };
        woven.retain(|other| *other != entry);
        let at = woven
            .iter()
            .position(|other| other == track_id)
            .context("the file has no place in the playlist")?;
        let next = woven[at + 1..]
            .iter()
            .find(|other| movable.contains(*other))
            .cloned();
        // a new entry stands at the end already
        if !added || next.is_some() {
            self.api
                .move_playlist_tracks(playlist_id, &[(entry.clone(), next)])
                .await?;
        }
        woven[at] = entry;
        self.keep_order(playlist_id, &woven)
    }

    /// Adds an upload to the end of a playlist and answers its entry. One that was deleted from
    /// the account since is forgotten, so the file goes up again.
    async fn add(&self, files: &Files, playlist_id: &str, video: &str) -> Result<String> {
        let failed = match self
            .api
            .add_playlist_tracks(playlist_id, &[video.to_owned()])
            .await
        {
            Ok(added) => return added.into_iter().next().context("YouTube names no entry"),
            Err(error) => error,
        };
        let listed = explore::uploads(&self.api).await?;
        if !listed
            .iter()
            .any(|one| one.track.id.as_deref() == Some(video))
        {
            for upload in files.ledger.uploads(&files.account)? {
                if upload.video_id.as_deref() == Some(video) {
                    files.ledger.drop_upload(&files.account, &upload)?;
                }
            }
        }
        Err(failed)
    }

    /// Lets `video` take the place of the older upload `old` in every playlist and among the
    /// likes, and only then deletes the old one, if Maple sent it. When it cannot be sure that
    /// nothing holds the old one any more, that stays in the account's uploads.
    async fn retire(
        &self,
        files: &Files,
        old: &Upload,
        video: &str,
        uploads: &[Upload],
    ) -> Result<()> {
        let Some(gone) = old.video_id.as_deref() else {
            return Ok(());
        };
        let others: HashMap<String, (i64, i64)> = uploads
            .iter()
            .filter(|other| {
                other.track_id != old.track_id && other.video_id.as_deref() == Some(gone)
            })
            .map(|other| (other.track_id.clone(), other.stamp))
            .collect();
        let now = stamps(others.keys().cloned().collect()).await?;
        // another file still has that sound, and its entries cannot be told from this one's
        if others
            .iter()
            .any(|(file, stamp)| now.get(file) == Some(stamp))
        {
            return files.ledger.drop_upload(&files.account, old);
        }

        let library = self.api.library_playlists().await?;
        let mut lists: HashSet<String> = self
            .api
            .addable_playlists(PREMIUM_PROBE)
            .await?
            .into_iter()
            .collect();
        let mut sure = library.len() < MANY_PLAYLISTS;
        lists.extend(
            library
                .into_iter()
                .filter_map(|list| library_playlist(list, ""))
                .filter(|list| list.owned)
                .map(|list| list.id),
        );
        for list in &lists {
            sure &= self.replace(list, gone, video).await?;
        }
        match self.api.playlist(LIKED_SONGS).await {
            Ok(likes) => {
                let mut likes = likes
                    .tracks
                    .iter()
                    .filter_map(|like| like.video_id.as_deref());
                if likes.any(|like| like == gone) {
                    self.api.rate_track(video, true).await?;
                }
            }
            Err(error) => {
                log::warn!("uploads: cannot read the likes: {error:#}");
                sure = false;
            }
        }

        if sure && old.state == UploadState::Up {
            let listed = explore::uploads(&self.api).await?;
            let there = |id: &str| {
                listed
                    .iter()
                    .find(|one| one.track.id.as_deref() == Some(id))
            };
            if there(video).is_none() {
                bail!("the new upload is not listed");
            }
            if let Some(entity) = there(gone).and_then(|one| one.entity.as_deref())
                && let Err(error) = self.api.delete_upload(entity).await
            {
                log::warn!("uploads: a replaced upload stays in the account: {error:#}");
            }
        } else {
            log::info!("uploads: a replaced upload stays in the account");
        }
        files.ledger.drop_upload(&files.account, old)
    }

    /// Lets `video` take the place of every copy of `gone` in a playlist, and reads it again to
    /// see that it did. Answers whether the playlist was listed whole.
    async fn replace(&self, playlist_id: &str, gone: &str, video: &str) -> Result<bool> {
        let entries_of = |tracks: &[ytmusic::Track], id: &str| -> Vec<Option<String>> {
            tracks
                .iter()
                .filter(|track| track.video_id.as_deref() == Some(id))
                .map(|track| track.set_video_id.clone())
                .collect()
        };
        let mut detail = self.api.playlist(playlist_id).await?;
        if detail.short() {
            tokio::time::sleep(SECOND_LOOK).await;
            detail = self.api.playlist(playlist_id).await?;
        }
        let whole = !detail.short();
        let named = |entries: Vec<Option<String>>| {
            entries
                .into_iter()
                .collect::<Option<Vec<String>>>()
                .context("YouTube does not name the entry of an upload")
        };
        let old = named(entries_of(&detail.tracks, gone))?;
        if old.is_empty() {
            return Ok(whole);
        }
        // copies of the new one beside the old one are from a try that was cut off
        let mut new = named(entries_of(&detail.tracks, video))?;
        let missing = old.len().saturating_sub(new.len());
        new.extend(
            self.api
                .add_playlist_tracks(playlist_id, &vec![video.to_owned(); missing])
                .await?,
        );
        let new = new.split_off(new.len() - old.len());
        let swaps: Vec<(String, (String, String))> = new
            .into_iter()
            .zip(old.into_iter().map(|entry| (gone.to_owned(), entry)))
            .collect();
        self.api
            .replace_playlist_tracks(playlist_id, &swaps)
            .await?;

        let order: Vec<String> = self
            .order(playlist_id)?
            .into_iter()
            .map(|entry| {
                let swap = swaps.iter().find(|(_, (_, old))| *old == entry);
                swap.map_or(entry, |(new, _)| new.clone())
            })
            .collect();
        self.keep_order(playlist_id, &order)?;

        let after = self.api.playlist(playlist_id).await?.tracks;
        let arrived: HashSet<Option<String>> = entries_of(&after, video).into_iter().collect();
        if !entries_of(&after, gone).is_empty()
            || !swaps
                .iter()
                .all(|(new, _)| arrived.contains(&Some(new.clone())))
        {
            bail!("the replaced upload is not in its place yet");
        }
        Ok(whole)
    }

    /// The picture a playlist shows, as a file. YouTube does not say whether it is one the
    /// listener chose or its own collage, so both come back; the picture of a song in the
    /// playlist, which a short one shows, and the one for an empty playlist do not.
    pub(super) async fn cover_file(&self, playlist_id: &str) -> Result<Option<PathBuf>> {
        let detail = self.api.playlist_page(playlist_id).await?;
        let picture = |url: &str| url.split(['=', '?']).next().map(str::to_owned);
        let Some(url) = detail.playlist.thumbnails.last().map(|one| one.url.clone()) else {
            return Ok(None);
        };
        let of_song = detail
            .tracks
            .iter()
            .flat_map(|track| &track.thumbnails)
            .any(|one| picture(&one.url) == picture(&url));
        if of_song || url.contains(".gstatic.com/") {
            return Ok(None);
        }
        let image = self
            .api
            .client()
            .get(cover::enlarged(&url, COVER_EDGE))
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .and_then(|reply| reply.error_for_status())
            .context("cannot load the cover of the playlist")?
            .bytes()
            .await
            .context("cannot load the cover of the playlist")?;
        let folder = dirs::cache_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join(storage::app_dir_name());
        std::fs::create_dir_all(&folder).context("cannot create the cache folder")?;
        // one file, written again for each playlist, so none is left behind
        let path = folder.join("playlist-cover");
        std::fs::write(&path, image).context("cannot keep the cover of the playlist")?;
        Ok(Some(path))
    }
}

/// A file as it is now, with what is known about the upload of its sound.
struct Sound {
    path: PathBuf,
    stamp: (i64, i64),
    hash: String,
    state: Option<UploadState>,
    video_id: Option<String>,
    known: Option<Vec<String>>,
}

/// The size and the time stamp of a file. Fails with [`UploadRefused`] for one YouTube does not
/// take by its kind or size, and with another error for one that cannot be read now.
fn stamp(path: &Path) -> Result<(i64, i64)> {
    let kind = path.extension().and_then(|kind| kind.to_str());
    if !kind.is_some_and(|kind| KINDS.contains(&kind.to_ascii_lowercase().as_str())) {
        return Err(UploadRefused.into());
    }
    let meta = std::fs::metadata(path).context("cannot look at the file")?;
    if !meta.is_file() || meta.len() == 0 || meta.len() >= LIMIT {
        return Err(UploadRefused.into());
    }
    let modified = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_millis() as i64);
    Ok((meta.len() as i64, modified))
}

/// The stamps of those of `files` that are on the disk and can go up.
async fn stamps(files: HashSet<String>) -> Result<HashMap<String, (i64, i64)>> {
    tokio::task::spawn_blocking(move || {
        let mut roots = HashMap::new();
        files
            .into_iter()
            .filter_map(|id| {
                let path = path_from_track_id(&id)?;
                let stamp = match on_disk(path, &mut roots) {
                    true => stamp(path).ok()?,
                    false => return None,
                };
                Some((id, stamp))
            })
            .collect()
    })
    .await
    .context("cannot look at the files")
}

/// The hash of the encoded sound of a file, which stays the same when its tags or its cover
/// change. A file no sound can be found in is [`UploadRefused`].
fn hash(path: &Path) -> Result<String> {
    // told apart from a file that cannot be read, which may work later
    std::fs::File::open(path).context("cannot open the file")?;
    let Some(mut sound) = open_sound(path, id3v2_end(path)) else {
        return Err(UploadRefused.into());
    };
    let mut hasher = Hasher::new(&SHA256);
    let mut packets = 0_usize;
    loop {
        match sound.format.next_packet() {
            Ok(packet) => {
                hasher.update(&packet.data);
                packets += 1;
            }
            Err(SoundError::IoError(error))
                if error.kind() != std::io::ErrorKind::UnexpectedEof =>
            {
                return Err(error).context("cannot read the file");
            }
            // damaged parts are left out, and a chain of streams goes on with the next
            Err(SoundError::DecodeError(_) | SoundError::ResetRequired) => {}
            Err(_) => break,
        }
    }
    if packets == 0 {
        return Err(UploadRefused.into());
    }
    let hash = hasher.finish();
    Ok(hash
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// `size` bytes of a file from `at` on.
async fn piece(path: &Path, at: u64, size: u64) -> Result<Vec<u8>> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let mut file = std::fs::File::open(path)?;
        file.seek(SeekFrom::Start(at))?;
        let mut piece = vec![0; size as usize];
        file.read_exact(&mut piece)?;
        std::io::Result::Ok(piece)
    })
    .await
    .context("cannot read the file")?
    .context("cannot read the file")
}

/// Whether an upload carries the name of the file, which is its title or, without tags, what it
/// is called on the disk, and its length.
fn same_song(file: &Track, upload: &Uploaded) -> bool {
    let path = file.id.as_deref().and_then(path_from_track_id);
    let on_disk = path.map(|path| [path.file_name(), path.file_stem()]);
    let named = same_text(&file.name, &upload.track.name)
        || on_disk
            .into_iter()
            .flatten()
            .flatten()
            .any(|name| same_text(&name.to_string_lossy(), &upload.track.name));
    named
        && (file.duration.is_zero() || file.duration.abs_diff(upload.track.duration) <= SAME_LENGTH)
}

/// Whether two texts read the same, whatever their case, spacing and punctuation.
fn same_text(left: &str, right: &str) -> bool {
    let plain = |text: &str| -> String {
        text.chars()
            .filter(|letter| letter.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    match (plain(left), plain(right)) {
        // a name of signs only
        (left_plain, right_plain) if left_plain.is_empty() && right_plain.is_empty() => {
            left.trim() == right.trim()
        }
        (left, right) => left == right,
    }
}
