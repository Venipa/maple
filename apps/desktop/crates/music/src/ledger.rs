//! What Maple itself keeps about playlists, shared by the providers.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};

use anyhow::{Context as _, Result};
use rusqlite::{OptionalExtension as _, params};
use storage::Database;

use crate::Track;
use crate::local::path_from_track_id;

/// What the flag of a playlist whose files are uploaded starts with, before the playlist's key.
const UPLOADING: &str = "upload:";

/// The playlist rows in Maple's own database and the files of the last scan. A clone reads and
/// writes the same ones.
#[derive(Clone)]
pub struct Ledger {
    database: Database,
    files: Arc<RwLock<Files>>,
}

/// The files of the last scan and where each one is among them.
#[derive(Default)]
struct Files {
    tracks: Arc<Vec<Track>>,
    at: HashMap<String, usize>,
}

/// How far the upload of a file got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UploadState {
    /// The last bytes went out, or were about to. The account may have it.
    Sent,
    /// The account lists it, and Maple sent it.
    Up,
    /// The account lists it, but had it before Maple sent anything. Never Maple's to delete.
    Found,
    /// The account does not take it.
    Refused,
}

impl UploadState {
    const ALL: [Self; 4] = [Self::Sent, Self::Up, Self::Found, Self::Refused];

    fn name(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Up => "up",
            Self::Found => "found",
            Self::Refused => "refused",
        }
    }
}

/// What Maple knows about sending one file, with the sound it had then, to one account. A file
/// whose sound changed has another one for each sound.
#[derive(Clone, Debug)]
pub(crate) struct Upload {
    pub track_id: String,
    /// The hash of the encoded sound, which tags and covers are no part of.
    pub hash: String,
    /// The size and the time stamp the file had when `hash` was read, so it is read again only
    /// when one of them changed.
    pub stamp: (i64, i64),
    pub state: UploadState,
    /// The song the account lists for it.
    pub video_id: Option<String>,
    /// While it is [`UploadState::Sent`], the uploads the account listed before, which cannot
    /// be this one. `None` when the account says it has the sound already.
    pub known: Option<Vec<String>>,
}

impl Files {
    fn get(&self, id: &str) -> Option<&Track> {
        self.tracks.get(*self.at.get(id)?)
    }
}

impl Ledger {
    pub fn new(database: Database) -> Self {
        Self {
            database,
            files: Arc::default(),
        }
    }

    /// Takes the files a scan found and writes down what those in a playlist look like now, so
    /// they can still be listed when they are gone.
    pub(crate) fn scanned(&self, tracks: Arc<Vec<Track>>) -> Result<()> {
        let mut at = HashMap::with_capacity(tracks.len());
        for (index, track) in tracks.iter().enumerate() {
            if let Some(id) = &track.id {
                at.entry(id.clone()).or_insert(index);
            }
        }
        *self.files.write().unwrap_or_else(PoisonError::into_inner) = Files { tracks, at };

        let connection = self.database.open()?;
        let mut query = connection
            .prepare("SELECT DISTINCT track_id FROM playlist_tracks WHERE track_id LIKE 'local:%'")
            .context("cannot read the files in playlists")?;
        let held = query
            .query_map([], |row| row.get::<_, String>(0))
            .context("cannot read the files in playlists")?
            .collect::<rusqlite::Result<Vec<_>>>()
            .context("cannot read the files in playlists")?;
        let found: Vec<Track> = {
            let files = self.files();
            held.iter()
                .filter_map(|id| files.get(id).cloned())
                .collect()
        };
        self.remember(&found)
    }

    /// Writes down what songs look like, for a playlist to show them without their source. A
    /// file is taken as the scan has it. A song known by little more than its name, as one
    /// dragged from the sidebar can be, never replaces what is known already.
    pub(crate) fn remember(&self, tracks: &[Track]) -> Result<()> {
        let mut connection = self.database.open()?;
        let transaction = connection
            .transaction()
            .context("cannot remember the songs of a playlist")?;
        let files = self.files();
        for track in tracks {
            let Some(id) = &track.id else {
                continue;
            };
            // which upload belongs to a file is another matter in every account
            let track = Track {
                upload: None,
                ..files.get(id).unwrap_or(track).clone()
            };
            let verb = match track.artists.is_empty() && track.duration.is_zero() {
                true => "IGNORE",
                false => "REPLACE",
            };
            let body =
                serde_json::to_string(&track).context("cannot encode a song of a playlist")?;
            transaction
                .execute(
                    &format!(
                        "INSERT OR {verb} INTO playlist_songs (track_id, track) VALUES (?, ?)"
                    ),
                    params![id, body],
                )
                .context("cannot remember a song of a playlist")?;
        }
        transaction
            .commit()
            .context("cannot remember the songs of a playlist")
    }

    /// One song for each of `ids`, never fewer: as the scan has it, else as it was remembered,
    /// else with nothing but a name. Whether a file that is not in the scan is still there is
    /// left open, see [`Self::listed`].
    pub(crate) fn known(&self, ids: &[String]) -> Vec<Track> {
        let mut found: Vec<Option<Track>> = {
            let files = self.files();
            ids.iter().map(|id| files.get(id).cloned()).collect()
        };
        if let Err(error) = self.recall(ids, &mut found) {
            log::warn!("ledger: cannot read the remembered songs: {error:#}");
        }
        ids.iter()
            .zip(found)
            .map(|(id, track)| track.unwrap_or_else(|| nameless(id)))
            .collect()
    }

    /// Fills the gaps in `found` with the remembered songs. One that cannot be decoded stays a
    /// gap.
    fn recall(&self, ids: &[String], found: &mut [Option<Track>]) -> Result<()> {
        if found.iter().all(Option::is_some) {
            return Ok(());
        }
        let connection = self.database.open()?;
        let mut query =
            connection.prepare("SELECT track FROM playlist_songs WHERE track_id = ?")?;
        for (id, track) in ids.iter().zip(found) {
            if track.is_none() {
                *track = query
                    .query_row(params![id], |row| row.get::<_, String>(0))
                    .optional()?
                    .and_then(|body| serde_json::from_str(&body).ok());
            }
        }
        Ok(())
    }

    /// The songs of [`Self::known`], a file that is not on the disk being unplayable. The disk is
    /// asked on a thread that may wait, since a network drive that is gone can take seconds.
    pub(crate) async fn listed(&self, ids: Vec<String>) -> Result<Vec<Track>> {
        let ledger = self.clone();
        tokio::task::spawn_blocking(move || {
            let mut tracks = ledger.known(&ids);
            let unscanned: Vec<bool> = {
                let files = ledger.files();
                ids.iter().map(|id| files.get(id).is_none()).collect()
            };
            let mut roots = HashMap::new();
            for ((id, track), unscanned) in ids.iter().zip(&mut tracks).zip(unscanned) {
                if let Some(path) = path_from_track_id(id).filter(|_| unscanned) {
                    track.playable = on_disk(path, &mut roots);
                }
            }
            tracks
        })
        .await
        .context("cannot list the songs of a playlist")
    }

    /// The entries kept for the playlist `key`, in order. For a playlist that is only in Maple
    /// the key is its id and each entry is a song's id. For one of a streaming account, which has
    /// entries only while it holds files, see [`weave`].
    pub(crate) fn order(&self, key: &str) -> Result<Vec<String>> {
        let connection = self.database.open()?;
        let mut query = connection
            .prepare("SELECT track_id FROM playlist_tracks WHERE playlist_id = ? ORDER BY position")
            .context("cannot read the order of a playlist")?;
        let rows = query
            .query_map(params![key], |row| row.get::<_, String>(0))
            .context("cannot read the order of a playlist")?;

        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("cannot read the order of a playlist")
    }

    /// Writes the order [`Self::order`] answers, replacing the whole one before. No entries
    /// forget it. An entry without a name could not be found again and is left out.
    pub(crate) fn set_order(&self, key: &str, entries: &[String]) -> Result<()> {
        let mut connection = self.database.open()?;
        let transaction = connection
            .transaction()
            .context("cannot keep the order of a playlist")?;
        transaction
            .execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?",
                params![key],
            )
            .context("cannot keep the order of a playlist")?;
        let named = entries.iter().filter(|entry| !entry.is_empty());
        for (position, entry) in (0_i64..).zip(named) {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position)
                     VALUES (?, ?, ?)",
                    params![key, entry, position],
                )
                .context("cannot keep the order of a playlist")?;
        }
        transaction
            .commit()
            .context("cannot keep the order of a playlist")
    }

    /// Every upload of `account`.
    pub(crate) fn uploads(&self, account: &str) -> Result<Vec<Upload>> {
        let connection = self.database.open()?;
        let mut query = connection
            .prepare(
                "SELECT track_id, hash, size, modified, state, video_id, known
                 FROM file_uploads WHERE account = ? ORDER BY track_id, hash",
            )
            .context("cannot read the uploads")?;
        let rows = query
            .query_map(params![account], |row| {
                let state: String = row.get(4)?;
                let known: Option<String> = row.get(6)?;
                Ok(Upload {
                    track_id: row.get(0)?,
                    hash: row.get(1)?,
                    stamp: (row.get(2)?, row.get(3)?),
                    // a state this Maple does not know is left alone, as a refused one is
                    state: UploadState::ALL
                        .into_iter()
                        .find(|known| known.name() == state)
                        .unwrap_or(UploadState::Refused),
                    video_id: row.get(5)?,
                    known: known.and_then(|known| serde_json::from_str(&known).ok()),
                })
            })
            .context("cannot read the uploads")?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
            .context("cannot read the uploads")
    }

    /// Writes down an upload of `account`, in place of what was known about it.
    pub(crate) fn keep_upload(&self, account: &str, upload: &Upload) -> Result<()> {
        let known = upload
            .known
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .context("cannot encode the known uploads")?;
        self.database
            .open()?
            .execute(
                "INSERT OR REPLACE INTO file_uploads
                 (account, track_id, hash, size, modified, state, video_id, known)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    account,
                    upload.track_id,
                    upload.hash,
                    upload.stamp.0,
                    upload.stamp.1,
                    upload.state.name(),
                    upload.video_id,
                    known
                ],
            )
            .context("cannot keep an upload")?;
        Ok(())
    }

    pub(crate) fn drop_upload(&self, account: &str, upload: &Upload) -> Result<()> {
        self.database
            .open()?
            .execute(
                "DELETE FROM file_uploads WHERE account = ? AND track_id = ? AND hash = ?",
                params![account, upload.track_id, upload.hash],
            )
            .context("cannot forget an upload")?;
        Ok(())
    }

    /// The keys, without `prefix`, of the playlists whose files are uploaded.
    pub(crate) fn uploading(&self, prefix: &str) -> Result<Vec<String>> {
        let prefix = format!("{UPLOADING}{prefix}");
        let connection = self.database.open()?;
        let mut query = connection
            .prepare(
                "SELECT substr(key, length(?1) + 1) FROM flags
                 WHERE substr(key, 1, length(?1)) = ?1 AND value = 1 ORDER BY key",
            )
            .context("cannot read which playlists upload")?;
        query
            .query_map(params![prefix], |row| row.get(0))
            .context("cannot read which playlists upload")?
            .collect::<rusqlite::Result<Vec<_>>>()
            .context("cannot read which playlists upload")
    }

    /// Whether the files of the playlist `key` are uploaded from now on.
    pub(crate) fn set_uploading(&self, key: &str, on: bool) -> Result<()> {
        let key = format!("{UPLOADING}{key}");
        let connection = self.database.open()?;
        match on {
            true => connection.execute(
                "INSERT OR REPLACE INTO flags (key, value) VALUES (?, 1)",
                params![key],
            ),
            false => connection.execute("DELETE FROM flags WHERE key = ?", params![key]),
        }
        .context("cannot change whether a playlist uploads")?;
        Ok(())
    }

    /// Takes a file that was deleted out of every playlist.
    pub(crate) fn forget(&self, track_id: &str) -> Result<()> {
        let mut connection = self.database.open()?;
        let transaction = connection
            .transaction()
            .context("cannot take a file out of the playlists")?;
        for table in ["playlist_tracks", "playlist_songs"] {
            transaction
                .execute(
                    &format!("DELETE FROM {table} WHERE track_id = ?"),
                    params![track_id],
                )
                .context("cannot take a file out of the playlists")?;
        }
        // an account's playlist without files has no remembered order
        transaction
            .execute(
                "DELETE FROM playlist_tracks WHERE playlist_id LIKE 'yt:%' AND playlist_id NOT IN
                 (SELECT playlist_id FROM playlist_tracks WHERE track_id LIKE 'local:%')",
                [],
            )
            .context("cannot take a file out of the playlists")?;
        transaction
            .commit()
            .context("cannot take a file out of the playlists")
    }

    fn files(&self) -> std::sync::RwLockReadGuard<'_, Files> {
        self.files.read().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Puts what `order` remembers of a playlist into what its service lists now. `listed` keeps its
/// own order. Everything else in `order`, the files and any entry the service did not list this
/// time, goes behind the nearest entry before it that is listed, or to the top without one.
pub(crate) fn weave(order: &[String], listed: &[String]) -> Vec<String> {
    let mut places = HashMap::with_capacity(listed.len());
    for (index, entry) in listed.iter().enumerate() {
        places.entry(entry.as_str()).or_insert(index + 1);
    }
    // what stands at the top, then what stands behind each listed entry
    let mut behind: Vec<Vec<String>> = vec![Vec::new(); listed.len() + 1];
    let mut place = 0;
    for entry in order {
        match places.get(entry.as_str()) {
            Some(&found) => place = found,
            None => behind[place].push(entry.clone()),
        }
    }
    let mut behind = behind.into_iter();
    let mut woven = behind.next().unwrap_or_default();
    for (entry, rest) in listed.iter().zip(behind) {
        woven.push(entry.clone());
        woven.extend(rest);
    }
    woven
}

/// A song nothing is known about but its id. A file is called what it is called on the disk.
fn nameless(id: &str) -> Track {
    let name = path_from_track_id(id)
        .and_then(Path::file_name)
        .map_or_else(|| id.to_owned(), |name| name.to_string_lossy().into_owned());
    Track {
        id: Some(id.to_owned()),
        name,
        playable: true,
        ..Track::default()
    }
}

/// Whether `path` is on the disk. Its drive or share is asked once and kept in `roots`, so a
/// dead one is waited for once and not for every file on it.
pub(crate) fn on_disk(path: &Path, roots: &mut HashMap<PathBuf, bool>) -> bool {
    let root = path.ancestors().last().unwrap_or(path);
    let reachable = *roots
        .entry(root.to_path_buf())
        .or_insert_with(|| root.exists());
    reachable && path.exists()
}
