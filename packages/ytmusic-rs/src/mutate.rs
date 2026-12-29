use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};

use crate::client::YtMusic;
use crate::context::Client;
use crate::nav::Nav as _;

/// How many songs one edit adds. YouTube takes this many at once.
const ADD_BATCH: usize = 50;

impl YtMusic {
    pub async fn rate_track(&self, video_id: &str, liked: bool) -> Result<()> {
        let endpoint = match liked {
            true => "like/like",
            false => "like/removelike",
        };
        self.execute(
            endpoint,
            Client::Music,
            json!({ "target": { "videoId": video_id } }),
        )
        .await?;
        Ok(())
    }

    /// Thumbs a track down, or takes the dislike back with `disliked` false. YouTube keeps one
    /// rating per track, so a dislike replaces a like and removing it leaves the track unrated.
    pub async fn dislike_track(&self, video_id: &str, disliked: bool) -> Result<()> {
        let endpoint = match disliked {
            true => "like/dislike",
            false => "like/removelike",
        };
        self.execute(
            endpoint,
            Client::Music,
            json!({ "target": { "videoId": video_id } }),
        )
        .await?;
        Ok(())
    }

    pub async fn rate_playlist(&self, playlist_id: &str, saved: bool) -> Result<()> {
        let endpoint = match saved {
            true => "like/like",
            false => "like/removelike",
        };
        self.execute(
            endpoint,
            Client::Music,
            json!({ "target": { "playlistId": playlist_id } }),
        )
        .await?;
        Ok(())
    }

    pub async fn create_playlist(&self, title: &str) -> Result<String> {
        let response = self
            .execute(
                "playlist/create",
                Client::Music,
                json!({ "title": title, "privacyStatus": "PRIVATE" }),
            )
            .await?;
        response
            .get("playlistId")
            .and_then(Value::as_str)
            .map(str::to_string)
            .context("create response has no playlistId")
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<()> {
        self.execute(
            "playlist/delete",
            Client::Music,
            json!({ "playlistId": strip_vl(playlist_id) }),
        )
        .await?;
        Ok(())
    }

    pub async fn rename_playlist(&self, playlist_id: &str, title: &str) -> Result<()> {
        self.edit_playlist(
            playlist_id,
            json!([{ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": title }]),
        )
        .await?;
        Ok(())
    }

    pub async fn set_playlist_privacy(&self, playlist_id: &str, public: bool) -> Result<()> {
        let privacy = match public {
            true => "PUBLIC",
            false => "PRIVATE",
        };
        self.edit_playlist(
            playlist_id,
            json!([{ "action": "ACTION_SET_PLAYLIST_PRIVACY", "playlistPrivacy": privacy }]),
        )
        .await?;
        Ok(())
    }

    /// Uploads `image` and makes it the playlist's thumbnail. YouTube crops it to a square, so
    /// a square picture shows as it is. An account that has not verified a phone number gets
    /// the upload through and the attach refused.
    pub async fn set_playlist_thumbnail(&self, playlist_id: &str, image: Vec<u8>) -> Result<()> {
        let blob = self.upload_playlist_image(image).await?;
        self.edit_playlist(
            playlist_id,
            json!([{
                "action": "ACTION_SET_CUSTOM_THUMBNAIL",
                "addedCustomThumbnail": {
                    "imageKey": thumbnail_key(),
                    "playlistScottyEncryptedBlobId": blob,
                },
            }]),
        )
        .await
        .context("cannot attach the thumbnail")?;
        Ok(())
    }

    /// Takes the playlist's own thumbnail off, so YouTube shows its collage again.
    pub async fn remove_playlist_thumbnail(&self, playlist_id: &str) -> Result<()> {
        self.edit_playlist(
            playlist_id,
            json!([{
                "action": "ACTION_REMOVE_CUSTOM_THUMBNAIL",
                "deletedCustomThumbnail": thumbnail_key(),
            }]),
        )
        .await?;
        Ok(())
    }

    /// Adds songs to the end of a playlist in order, in batches. A song it holds already goes in
    /// once more. YouTube leaves out an id it does not know and calls that a success, so the
    /// songs it names in its replies are counted, and fewer than were sent is an error. The
    /// others are in by then, and a refused batch leaves the ones before it in. Answers the
    /// `setVideoId` each song got, in the order they were given.
    pub async fn add_playlist_tracks(
        &self,
        playlist_id: &str,
        video_ids: &[String],
    ) -> Result<Vec<String>> {
        let mut added = Vec::with_capacity(video_ids.len());
        for batch in video_ids.chunks(ADD_BATCH) {
            let actions = batch
                .iter()
                .map(|video_id| {
                    json!({
                        "action": "ACTION_ADD_VIDEO",
                        "addedVideoId": video_id,
                        "dedupeOption": "DEDUPE_OPTION_SKIP",
                    })
                })
                .collect();
            let reply = self.edit_playlist(playlist_id, actions).await?;
            added.extend(
                reply
                    .items(&["playlistEditResults"])
                    .iter()
                    .filter_map(|result| {
                        result.str_at(&["playlistEditVideoAddedResultData", "setVideoId"])
                    })
                    .map(str::to_string),
            );
        }
        if added.len() < video_ids.len() {
            bail!("YouTube took {} of {} songs", added.len(), video_ids.len());
        }
        Ok(added)
    }

    /// Moves entries of a playlist in one edit. Each move names the entry and the one it goes in
    /// front of by their `setVideoId`, or none to go to the end. YouTube makes them one after
    /// another, so a move counts on the ones before it.
    pub async fn move_playlist_tracks(
        &self,
        playlist_id: &str,
        moves: &[(String, Option<String>)],
    ) -> Result<()> {
        let actions = moves
            .iter()
            .map(|(entry, successor)| {
                let mut action = json!({
                    "action": "ACTION_MOVE_VIDEO_BEFORE",
                    "setVideoId": entry,
                });
                if let Some(successor) = successor {
                    action["movedSetVideoIdSuccessor"] = json!(successor);
                }
                action
            })
            .collect();
        self.edit_playlist(playlist_id, actions).await?;
        Ok(())
    }

    /// Takes entries out of a playlist in one edit, each named by its video id and its
    /// `setVideoId`.
    pub async fn remove_playlist_tracks(
        &self,
        playlist_id: &str,
        entries: &[(String, String)],
    ) -> Result<()> {
        let actions = entries
            .iter()
            .map(|(video_id, set_video_id)| {
                json!({
                    "action": "ACTION_REMOVE_VIDEO",
                    "setVideoId": set_video_id,
                    "removedVideoId": video_id,
                })
            })
            .collect();
        self.edit_playlist(playlist_id, actions).await?;
        Ok(())
    }

    /// Puts entries of a playlist in the place of others in one edit: each new one, named by its
    /// `setVideoId`, goes in front of the old one, named by its video id and its `setVideoId`,
    /// and the old one is taken out.
    pub async fn replace_playlist_tracks(
        &self,
        playlist_id: &str,
        swaps: &[(String, (String, String))],
    ) -> Result<()> {
        let actions = swaps
            .iter()
            .flat_map(|(new, (old_video, old))| {
                [
                    json!({
                        "action": "ACTION_MOVE_VIDEO_BEFORE",
                        "setVideoId": new,
                        "movedSetVideoIdSuccessor": old,
                    }),
                    json!({
                        "action": "ACTION_REMOVE_VIDEO",
                        "setVideoId": old,
                        "removedVideoId": old_video,
                    }),
                ]
            })
            .collect();
        self.edit_playlist(playlist_id, actions).await?;
        Ok(())
    }

    /// The one way to change a playlist, and answers YouTube's reply. YouTube answers 200 with a
    /// failed status for an edit it turned down, which is an error here.
    async fn edit_playlist(&self, playlist_id: &str, actions: Value) -> Result<Value> {
        let reply = self
            .execute(
                "browse/edit_playlist",
                Client::Music,
                json!({ "playlistId": strip_vl(playlist_id), "actions": actions }),
            )
            .await?;
        match reply["status"].as_str() {
            Some("STATUS_SUCCEEDED") => Ok(reply),
            status => bail!(
                "YouTube refused the edit: {}",
                status.unwrap_or("no status")
            ),
        }
    }
}

/// Which picture slot of a playlist the custom thumbnail goes in.
fn thumbnail_key() -> Value {
    json!({ "name": "studio_square_thumbnail", "type": "PLAYLIST_IMAGE_TYPE_CUSTOM_THUMBNAIL" })
}

fn strip_vl(playlist_id: &str) -> &str {
    playlist_id.trim_start_matches("VL")
}
