use anyhow::Result;
use serde_json::{Value, json};

use crate::browse::MAX_PAGES;
use crate::client::{SignedOut, YtMusic};
use crate::context::Client;
use crate::dedup;
use crate::models::{Album, Identity, Playlist, Profile, Track, TrackKind};
use crate::nav::{Nav as _, find_all};
use crate::parse;

pub const LIKED_SONGS: &str = "LM";
const LIBRARY_ALBUMS: &str = "FEmusic_liked_albums";
const LIBRARY_PLAYLISTS: &str = "FEmusic_liked_playlists";
const RESOLVE_CONCURRENCY: usize = 6;

impl YtMusic {
    pub async fn liked_songs(&self) -> Result<Vec<Track>> {
        // the likes have no limit of their own, and showing the latest beats showing none
        let detail = self.playlist_pages(LIKED_SONGS).await?;
        if detail.continuation.is_some() {
            log::warn!(
                "library: only the latest {} likes are read",
                detail.tracks.len()
            );
        }
        Ok(dedup::collapse(detail.tracks))
    }

    pub async fn track_duration(&self, video_id: &str) -> Option<std::time::Duration> {
        let response = self
            .execute("next", Client::Music, json!({ "videoId": video_id }))
            .await
            .ok()?;
        parse::find_renderers(&response, "playlistPanelVideoRenderer")
            .into_iter()
            .find_map(|renderer| renderer.run_text(&["lengthText"]))
            .as_deref()
            .and_then(crate::util::parse_clock)
    }

    /// The song and music video YouTube Music links to `video_id`, for its Song | Video switch.
    /// `None` when the track has no linked half.
    pub async fn counterpart(&self, video_id: &str) -> Result<Option<crate::models::Counterpart>> {
        let response = self
            .execute("next", Client::Music, json!({ "videoId": video_id }))
            .await?;
        Ok(parse::counterpart(&response, video_id))
    }

    pub async fn resolve_song(&self, track: &Track) -> Result<Option<Track>> {
        if !track.is_video() {
            return Ok(None);
        }
        let query = dedup::search_query(track);
        let candidates = self.search_songs_with(&query, false).await?;
        Ok(dedup::best_song_match(track, candidates))
    }

    pub async fn liked_songs_resolved(self: &std::sync::Arc<Self>) -> Result<Vec<Track>> {
        let raw = self.liked_songs().await?;
        let resolved = self.resolve_videos(raw).await;
        Ok(dedup::collapse(resolved))
    }

    /// Keeps each music video but plays its matching song: the song's id, length and album.
    pub async fn swap_playable(self: &std::sync::Arc<Self>, tracks: Vec<Track>) -> Vec<Track> {
        self.with_songs(tracks, |mut track, song| {
            track.video_id = song.video_id;
            if song.duration.is_some() {
                track.duration = song.duration;
            }
            track.kind = TrackKind::Song;
            if track.album.is_none() {
                track.album = song.album;
            }
            track
        })
        .await
    }

    /// Replaces each music video with its matching song.
    pub async fn resolve_videos(self: &std::sync::Arc<Self>, tracks: Vec<Track>) -> Vec<Track> {
        self.with_songs(tracks, |_, song| song).await
    }

    /// Looks up the song matching each music video in `tracks`, through the resolve cache, and
    /// hands both to `merge`. Other tracks and videos with no match come back as they were, in
    /// order. A lookup that fails is not cached, so it is asked again next time.
    async fn with_songs(
        self: &std::sync::Arc<Self>,
        tracks: Vec<Track>,
        merge: fn(Track, Track) -> Track,
    ) -> Vec<Track> {
        use tokio::sync::Semaphore;
        let limit = std::sync::Arc::new(Semaphore::new(RESOLVE_CONCURRENCY));
        let mut tasks = tokio::task::JoinSet::new();
        for (index, track) in tracks.into_iter().enumerate() {
            let api = self.clone();
            let limit = limit.clone();
            tasks.spawn(async move {
                let Some(video_id) = track.video_id.clone().filter(|_| track.is_video()) else {
                    return (index, track);
                };
                let song = match api.resolve_cache.get(&video_id).await {
                    Some(cached) => cached,
                    None => {
                        let _permit = limit.acquire().await;
                        match api.resolve_song(&track).await {
                            Ok(resolved) => {
                                api.resolve_cache.put(video_id, resolved.clone()).await;
                                resolved
                            }
                            Err(_) => None,
                        }
                    }
                };
                match song {
                    Some(song) => (index, merge(track, song)),
                    None => (index, track),
                }
            });
        }
        let mut resolved: Vec<(usize, Track)> = Vec::new();
        while let Some(result) = tasks.join_next().await {
            if let Ok(pair) = result {
                resolved.push(pair);
            }
        }
        self.resolve_cache.flush().await;
        resolved.sort_by_key(|(index, _)| *index);
        resolved.into_iter().map(|(_, track)| track).collect()
    }

    pub async fn library_albums(&self) -> Result<Vec<Album>> {
        self.library_grid(LIBRARY_ALBUMS, parse::two_row_album)
            .await
    }

    pub async fn library_playlists(&self) -> Result<Vec<Playlist>> {
        let mut playlists = self
            .library_grid(LIBRARY_PLAYLISTS, parse::two_row_playlist)
            .await?;
        playlists.retain(|playlist| playlist.id != LIKED_SONGS);
        Ok(playlists)
    }

    /// The ids of every playlist the account may add `video_id` to, as YouTube's own "Save to
    /// playlist" menu lists them: its own playlists and those it collaborates on. The endpoint
    /// answers for a given video, so any playable one serves to read the list.
    pub async fn addable_playlists(&self, video_id: &str) -> Result<Vec<String>> {
        let response = self
            .execute(
                "playlist/get_add_to_playlist",
                Client::Music,
                json!({ "videoIds": [video_id], "excludeWatchLater": true }),
            )
            .await?;
        Ok(parse::addable_playlist_ids(&response))
    }

    /// Every item `read` accepts on a library grid. The grid sends about two dozen items a page,
    /// so later pages are fetched until it runs out or `MAX_PAGES` is reached, and a page that
    /// fails fails the whole list.
    async fn library_grid<T>(
        &self,
        browse_id: &str,
        read: fn(&Value) -> Option<T>,
    ) -> Result<Vec<T>> {
        let mut response = self
            .execute("browse", Client::Music, json!({ "browseId": browse_id }))
            .await?;
        let mut items = Vec::new();
        let mut pages = 0;
        loop {
            items.extend(
                parse::find_renderers(&response, "musicTwoRowItemRenderer")
                    .into_iter()
                    .filter_map(read),
            );
            pages += 1;
            let Some(token) = grid_continuation(&response).filter(|_| pages < MAX_PAGES) else {
                break;
            };
            response = self
                .execute("browse", Client::Music, json!({ "continuation": token }))
                .await?;
        }
        Ok(items)
    }

    pub async fn profile(&self) -> Result<Profile> {
        match self.is_cookie_auth() {
            true => self.profile_from_menu(None).await,
            false => self.profile_from_accounts().await,
        }
    }

    /// Restores a cookie session for a saved `Identity::key`. A successful menu response can
    /// omit the header even when the account switcher still lists the signed-in channel.
    pub async fn restore_profile(&self, key: &str) -> Result<Profile> {
        self.profile_from_menu(Some(key)).await
    }

    async fn profile_from_menu(&self, stored: Option<&str>) -> Result<Profile> {
        let response = self
            .execute("account/account_menu", Client::Music, json!({}))
            .await?;
        let Some(account) = parse::find_renderer(&response, "activeAccountHeaderRenderer") else {
            log::debug!(
                "profile: account_menu has no active account, response holds {}",
                fields(&response)
            );
            if let Some(key) = stored {
                let switcher = self.account_switcher().await?;
                return stored_profile(&switcher, key, self.page_id.as_deref());
            }
            return Err(anyhow::Error::new(SignedOut).context("account menu has no active account"));
        };
        log::debug!(
            "profile: activeAccountHeaderRenderer holds {}",
            fields(account)
        );
        Ok(profile(account))
    }

    /// The switcher alone, without the sign-in flow's fallback to the account menu.
    async fn account_switcher(&self) -> Result<Value> {
        self.execute(
            "account/accounts_list",
            Client::Web,
            json!({ "requestType": "ACCOUNTS_LIST_REQUEST_TYPE_ACCOUNT_SWITCHER" }),
        )
        .await
    }

    pub async fn identities(&self) -> Result<Vec<Identity>> {
        let response = self.account_switcher().await;
        let found = match &response {
            Ok(response) => enabled_identities(response).collect::<Vec<_>>(),
            Err(error) => {
                log::debug!("identities: the account switcher did not answer: {error:#}");
                Vec::new()
            }
        };
        log::debug!(
            "identities: authuser {} sees {} in the switcher",
            self.authuser(),
            found.len()
        );
        if !found.is_empty() {
            return Ok(found);
        }
        if let Ok(response) = &response {
            log::debug!(
                "identities: the switcher named no account, response holds {}",
                fields(response)
            );
        }
        Ok(vec![Identity {
            profile: self.profile().await?,
            page_id: None,
        }])
    }

    async fn profile_from_accounts(&self) -> Result<Profile> {
        let response = self
            .execute("account/accounts_list", Client::Tv, json!({}))
            .await?;
        let Some(account) = parse::find_renderer(&response, "accountItem") else {
            log::debug!(
                "profile: accounts_list has no accountItem, response holds {}",
                fields(&response)
            );
            anyhow::bail!("accounts list has no account");
        };
        log::debug!("profile: accountItem holds {}", fields(account));
        Ok(profile(account))
    }
}

fn enabled_identities(response: &Value) -> impl Iterator<Item = Identity> {
    parse::find_renderers(response, "accountItem")
        .into_iter()
        .filter(|item| item.at(&["isDisabled"]).and_then(Value::as_bool) != Some(true))
        .map(identity)
}

/// A switcher can offer several channels. A display name alone cannot identify the saved one.
fn stored_profile(response: &Value, key: &str, page_id: Option<&str>) -> Result<Profile> {
    enabled_identities(response)
        .find(|account| {
            account.page_id.as_deref() == page_id
                && (page_id.is_some() || account.profile.email.is_some())
                && account.key() == key
        })
        .map(|account| account.profile)
        .ok_or_else(|| anyhow::Error::new(SignedOut).context("switcher has no matching account"))
}

fn identity(item: &Value) -> Identity {
    Identity {
        profile: profile(item),
        page_id: page_id(item),
    }
}

fn profile(node: &Value) -> Profile {
    let email = node
        .run_text(&["channelHandle"])
        .or_else(|| node.run_text(&["email"]))
        .or_else(|| node.run_text(&["accountByline"]));
    let name = node
        .run_text(&["accountName"])
        .or_else(|| email.clone())
        .unwrap_or_else(|| "YouTube Music".to_string());
    Profile {
        name,
        email,
        thumbnails: parse::thumbnails(node),
    }
}

fn page_id(item: &Value) -> Option<String> {
    let mut found = Vec::new();
    find_all(item, "pageIdToken", &mut found);
    found
        .into_iter()
        .find_map(|token| token.str_at(&["pageId"]).map(str::to_string))
}

/// The names of the top-level fields of `value`, for a log line. Account responses carry the
/// user's name, handle and email, so a log lists the fields it found and never their contents.
fn fields(value: &Value) -> String {
    match value.as_object() {
        Some(object) => object
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", "),
        None => "no object".to_string(),
    }
}

/// The token for a library grid's next page. Only the grid's own continuation counts, since the
/// sort chips on the same page carry reload tokens that would start the grid over.
fn grid_continuation(response: &Value) -> Option<String> {
    parse::find_renderers(response, "gridRenderer")
        .into_iter()
        .chain(parse::find_renderers(response, "gridContinuation"))
        .find_map(parse::shelf_continuation)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_the_saved_account_even_when_it_is_not_first() {
        let switcher = json!({"actions": [
            {"accountItem": {"channelHandle": "@other"}},
            {"accountItem": {
                "accountName": {"simpleText": "New name"},
                "channelHandle": {"runs": [{"text": "@saved"}]}
            }}
        ]});
        let profile = stored_profile(&switcher, "@saved", None).unwrap();
        assert_eq!(profile.name, "New name");
    }

    #[test]
    fn restores_a_brand_channel_by_its_page_only() {
        let switcher = json!({"accountItem": {
            "accountName": "Brand",
            "channelHandle": "@saved",
            "serviceEndpoint": {"pageIdToken": {"pageId": "page"}}
        }});
        let profile = stored_profile(&switcher, "page", Some("page")).unwrap();
        assert_eq!(profile.name, "Brand");
        assert!(stored_profile(&switcher, "page", Some("other")).is_err());
        assert!(stored_profile(&switcher, "page", None).is_err());
    }

    #[test]
    fn nothing_else_in_the_switcher_can_restore_the_saved_account() {
        for switcher in [
            json!({"actions": []}),
            json!({"accountItem": {"channelHandle": "@other"}}),
            json!({"accountItem": {"channelHandle": "@saved", "isDisabled": true}}),
            json!({"accountItem": {"accountName": "@saved"}}),
        ] {
            let error = stored_profile(&switcher, "@saved", None).unwrap_err();
            assert!(error.is::<SignedOut>());
        }
    }
}
