//! The likes a guest keeps on this machine. A guest session has no account to rate a track on,
//! so the like lives in `state.sqlite` beside the local favorites, with the track itself so the
//! Liked songs list can draw it without asking the provider.

use anyhow::{Context as _, Result};
use music::Track;
use rusqlite::params;
use storage::Database;

#[derive(Clone)]
pub(crate) struct GuestLikes {
    database: Database,
}

impl GuestLikes {
    pub(crate) fn new(database: Database) -> Self {
        Self { database }
    }

    /// Keeps `track` as liked, or drops it.
    pub(crate) fn set(&self, track: &Track, liked: bool) -> Result<()> {
        let Some(id) = track.id.as_deref() else {
            return Ok(());
        };
        let connection = self.database.open()?;
        match liked {
            true => connection.execute(
                "INSERT OR REPLACE INTO guest_likes (track_id, added_at, track) VALUES (?, ?, ?)",
                params![
                    id,
                    track.added_at.unwrap_or_default(),
                    serde_json::to_string(track).context("cannot encode a liked track")?
                ],
            ),
            false => connection.execute("DELETE FROM guest_likes WHERE track_id = ?", params![id]),
        }
        .context("cannot update a guest like")?;
        Ok(())
    }

    /// The liked tracks, newest first.
    pub(crate) fn all(&self) -> Result<Vec<Track>> {
        let connection = self.database.open()?;
        let mut query = connection
            .prepare("SELECT track FROM guest_likes ORDER BY added_at DESC")
            .context("cannot read guest likes")?;
        let rows = query
            .query_map([], |row| row.get::<_, String>(0))
            .context("cannot read guest likes")?;
        let mut tracks = Vec::new();
        for row in rows {
            let encoded = row.context("cannot read guest likes")?;
            // one row a newer or older build wrote differently must not hide every other like
            match serde_json::from_str(&encoded) {
                Ok(track) => tracks.push(track),
                Err(error) => log::warn!("guest likes: skipping a liked track: {error}"),
            }
        }
        Ok(tracks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_guest_like_survives_reopening_and_unliking_removes_it() {
        let root = std::env::var_os("TMP")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join(format!("maple-guest-likes-{}", std::process::id()));
        let path = root.join("state.sqlite");
        let track = Track {
            id: Some("abc".into()),
            name: "Beat It".into(),
            added_at: Some(5),
            ..Track::default()
        };

        GuestLikes::new(Database::at(path.clone()))
            .set(&track, true)
            .unwrap();
        let likes = GuestLikes::new(Database::at(path));
        assert_eq!(likes.all().unwrap(), vec![track.clone()]);
        likes.set(&track, false).unwrap();
        assert!(likes.all().unwrap().is_empty());
        std::fs::remove_dir_all(root).ok();
    }
}
