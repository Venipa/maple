use anyhow::{Context as _, Result, bail};
use serde_json::{Value, json};
use ytmusic::nav::{Nav as _, find_all};
use ytmusic::{Client, YtMusic, parse};

use crate::youtube::{genres, subscriptions, wire};
use crate::{Album, GenreSection, SavedArtist, Track};

const EXPLORE: &str = "FEmusic_explore";
const NEW_RELEASES: &str = "FEmusic_new_releases";
const CHARTS: &str = "FEmusic_charts";
const UPLOADED_TRACKS: &str = "FEmusic_library_privately_owned_tracks";
const UPLOADED_RELEASES: &str = "FEmusic_library_privately_owned_releases";
const UPLOADED_ARTISTS: &str = "FEmusic_library_privately_owned_artists";
/// The id prefixes of an artist an upload belongs to, beside a channel's own.
const ARTIST_PREFIXES: [&str; 2] = ["UC", "MPLAUC"];
/// The most pages read of an upload list before it is taken as whole.
const MAX_PAGES: usize = 50;
/// The most pages of a list that has to be read whole. YouTube keeps 100,000 uploads.
const WHOLE_PAGES: usize = 1000;
/// The menu command in the row of an upload that deletes it.
const DELETE_UPLOAD: &str = "musicDeletePrivatelyOwnedEntityCommand";
/// The page type of the Related tab a track's watch page links to, whose ids start `MPTRt`.
const RELATED: &str = "MUSIC_PAGE_TYPE_TRACK_RELATED";
/// The shelf of music videos, which Maple leaves out.
const VIDEOS: &str = "Music videos";

/// The shelves of the Explore landing page.
pub(crate) async fn explore(api: &YtMusic) -> Result<Vec<GenreSection>> {
    shelves(api, EXPLORE).await
}

/// The shelves of the New releases page, without the music videos: Maple plays audio only.
pub(crate) async fn new_releases(api: &YtMusic) -> Result<Vec<GenreSection>> {
    let mut found = shelves(api, NEW_RELEASES).await?;
    found.retain(|section| section.title != VIDEOS);
    Ok(found)
}

/// The shelves of the Charts page: top songs, top artists, trending.
pub(crate) async fn charts(api: &YtMusic) -> Result<Vec<GenreSection>> {
    shelves(api, CHARTS).await
}

/// The Related tab of `video_id`'s watch page: songs, playlists and artists like it. The tab's
/// browse id only comes with the watch page, so that is asked for first. A track without the
/// tab has no shelves.
pub(crate) async fn related(api: &YtMusic, video_id: &str) -> Result<Vec<GenreSection>> {
    let next = api
        .execute("next", Client::Music, json!({ "videoId": video_id }))
        .await
        .with_context(|| format!("cannot load the watch page of {video_id}"))?;
    let Some(browse_id) = related_id(&next) else {
        return Ok(Vec::new());
    };
    shelves(api, browse_id).await
}

/// The browse id of the Related tab in a `next` answer.
fn related_id(next: &Value) -> Option<&str> {
    parse::find_renderers(next, "browseEndpoint")
        .into_iter()
        .find_map(|endpoint| {
            let kind = endpoint.str_at(&[
                "browseEndpointContextSupportedConfigs",
                "browseEndpointContextMusicConfig",
                "pageType",
            ]);
            let id = endpoint.str_at(&["browseId"])?;
            (kind == Some(RELATED) || id.starts_with("MPTRt")).then_some(id)
        })
}

/// Every song the account uploaded. A guest has none and the request is refused.
pub(crate) async fn uploaded_tracks(api: &YtMusic) -> Result<Vec<Track>> {
    Ok(pages(api, UPLOADED_TRACKS, MAX_PAGES)
        .await?
        .iter()
        .flat_map(|page| parse::find_renderers(page, "musicResponsiveListItemRenderer"))
        .filter_map(parse::list_item_track)
        .enumerate()
        .map(|(index, track)| wire::track(track, index as u32))
        .collect())
}

/// One song of the account's uploads.
pub(crate) struct Uploaded {
    pub track: Track,
    /// What `YtMusic::delete_upload` calls it.
    pub entity: Option<String>,
}

/// The uploads of the account like [`uploaded_tracks`], but whole or not at all: whoever compares
/// two readings must not take a song beyond the last page for a new or a missing one.
pub(crate) async fn uploads(api: &YtMusic) -> Result<Vec<Uploaded>> {
    let pages = pages(api, UPLOADED_TRACKS, WHOLE_PAGES).await?;
    if pages
        .last()
        .is_some_and(|last| subscriptions::next_page(last).is_some())
    {
        bail!("the list of uploads does not end");
    }
    Ok(pages
        .iter()
        .flat_map(|page| parse::find_renderers(page, "musicResponsiveListItemRenderer"))
        .filter_map(|row| {
            let mut commands = Vec::new();
            find_all(row, DELETE_UPLOAD, &mut commands);
            Some(Uploaded {
                track: wire::track(parse::list_item_track(row)?, 0),
                entity: commands
                    .into_iter()
                    .find_map(|command| command.str_at(&["entityId"]))
                    .map(str::to_owned),
            })
        })
        .collect())
}

/// Every release the account uploaded, as albums.
pub(crate) async fn uploaded_albums(api: &YtMusic) -> Result<Vec<Album>> {
    Ok(pages(api, UPLOADED_RELEASES, MAX_PAGES)
        .await?
        .iter()
        .flat_map(|page| parse::find_renderers(page, "musicTwoRowItemRenderer"))
        .filter_map(parse::two_row_album)
        .map(wire::album)
        .collect())
}

/// Every artist the account's uploads are by.
pub(crate) async fn uploaded_artists(api: &YtMusic) -> Result<Vec<SavedArtist>> {
    Ok(pages(api, UPLOADED_ARTISTS, MAX_PAGES)
        .await?
        .iter()
        .flat_map(|page| parse::find_renderers(page, "musicResponsiveListItemRenderer"))
        .filter_map(|row| subscriptions::artist_row(row, &ARTIST_PREFIXES))
        .collect())
}

async fn shelves(api: &YtMusic, browse_id: &str) -> Result<Vec<GenreSection>> {
    let answer = api
        .execute("browse", Client::Music, json!({ "browseId": browse_id }))
        .await
        .with_context(|| format!("cannot load {browse_id}"))?;
    Ok(sections(&answer))
}

/// The carousel shelves of a page, in YouTube's order, leaving out the empty ones.
fn sections(answer: &Value) -> Vec<GenreSection> {
    parse::find_renderers(answer, "musicCarouselShelfRenderer")
        .into_iter()
        .filter_map(genres::section)
        .collect()
}

/// A library list's first page and every page after it, up to `limit`.
async fn pages(api: &YtMusic, browse_id: &str, limit: usize) -> Result<Vec<Value>> {
    let mut response = api
        .execute("browse", Client::Music, json!({ "browseId": browse_id }))
        .await
        .with_context(|| format!("cannot load {browse_id}"))?;
    let mut all = Vec::new();
    for page in 1..=limit {
        let next = subscriptions::next_page(&response);
        all.push(response);
        let Some(token) = next else {
            break;
        };
        response = api
            .execute("browse", Client::Music, json!({ "continuation": token }))
            .await
            .with_context(|| format!("cannot load page {} of {browse_id}", page + 1))?;
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use crate::GenreItem;

    use super::*;

    fn run(text: &str) -> Value {
        json!({ "runs": [{ "text": text }] })
    }

    fn album_card(title: &str, id: &str) -> Value {
        json!({ "musicTwoRowItemRenderer": {
            "title": run(title),
            "subtitle": { "runs": [{ "text": "Single" }, { "text": " • " }, { "text": "2024" }] },
            "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
            "thumbnailRenderer": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [
                { "url": "https://img/a.jpg", "width": 226, "height": 226 }
            ] } } }
        } })
    }

    fn artist_row(name: &str, id: &str) -> Value {
        json!({ "musicResponsiveListItemRenderer": {
            "navigationEndpoint": { "browseEndpoint": { "browseId": id } },
            "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": run(name) } }]
        } })
    }

    fn song_row(title: &str, video: &str) -> Value {
        json!({ "musicResponsiveListItemRenderer": {
            "playlistItemData": { "videoId": video },
            "flexColumns": [{ "musicResponsiveListItemFlexColumnRenderer": { "text": run(title) } }]
        } })
    }

    fn shelf(title: &str, contents: Vec<Value>) -> Value {
        json!({ "musicCarouselShelfRenderer": {
            "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": run(title) } },
            "contents": contents
        } })
    }

    #[test]
    fn sections_keep_the_page_order_and_skip_empty_shelves() {
        let page = json!({ "contents": [
            shelf("New albums & singles", vec![album_card("Eternal Blue", "MPREb_1")]),
            shelf("Empty", vec![]),
            shelf("Top artists", vec![artist_row("Spiritbox", "UCabc")]),
        ] });
        let found = sections(&page);
        let titles: Vec<_> = found.iter().map(|section| section.title.as_str()).collect();
        assert_eq!(titles, ["New albums & singles", "Top artists"]);
        assert!(
            matches!(&found[0].items[0], GenreItem::Album(album) if album.name == "Eternal Blue")
        );
        assert!(matches!(&found[1].items[0], GenreItem::Artist(artist) if artist.id == "UCabc"));
    }

    #[test]
    fn a_chart_song_row_is_a_track() {
        let page = json!({ "contents": [shelf("Top songs", vec![song_row("Holy Roller", "vid12345678")])] });
        let found = sections(&page);
        assert!(
            matches!(&found[0].items[0], GenreItem::Track(track) if track.id.as_deref() == Some("vid12345678"))
        );
    }

    #[test]
    fn a_category_button_is_a_genre() {
        let button = json!({ "musicNavigationButtonRenderer": {
            "buttonText": run("Chill"),
            "clickCommand": { "browseEndpoint": { "params": "ggMPOg" } }
        } });
        let found = sections(&json!({ "contents": [shelf("Moods & genres", vec![button])] }));
        assert!(
            matches!(&found[0].items[0], GenreItem::Genre(genre) if genre.name == "Chill" && genre.id == "ggMPOg")
        );
    }

    #[test]
    fn uploaded_artists_accept_upload_ids_only_with_a_known_prefix() {
        let page = json!({ "contents": [
            artist_row("Mine", "MPLAUCxyz"),
            artist_row("Channel", "UCabc"),
            artist_row("Other", "VLPL1"),
        ] });
        let found: Vec<_> = parse::find_renderers(&page, "musicResponsiveListItemRenderer")
            .into_iter()
            .filter_map(|row| subscriptions::artist_row(row, &ARTIST_PREFIXES))
            .map(|artist| artist.name)
            .collect();
        assert_eq!(found, ["Mine", "Channel"]);
    }

    #[test]
    fn an_uploaded_release_is_an_album() {
        let card = album_card("Demo", "FEmusic_library_privately_owned_release_detailabc");
        let album = parse::two_row_album(&card)
            .map(wire::album)
            .expect("an album");
        assert_eq!(album.name, "Demo");
        assert_eq!(
            album.id,
            "FEmusic_library_privately_owned_release_detailabc"
        );
    }

    #[test]
    fn the_watch_page_names_the_related_tab() {
        let tab = |id: &str, kind: &str| {
            json!({ "tabRenderer": { "endpoint": { "browseEndpoint": {
                "browseId": id,
                "browseEndpointContextSupportedConfigs": { "browseEndpointContextMusicConfig": {
                    "pageType": kind
                } }
            } } } })
        };
        let next = json!({ "contents": { "singleColumnMusicWatchNextResultsRenderer": {
            "tabbedRenderer": { "watchNextTabbedResultsRenderer": { "tabs": [
                { "tabRenderer": { "title": "Up next" } },
                tab("MPLYt_lyrics", "MUSIC_PAGE_TYPE_TRACK_LYRICS"),
                tab("MPTRt_related", "MUSIC_PAGE_TYPE_TRACK_RELATED"),
            ] } }
        } } });
        assert_eq!(related_id(&next), Some("MPTRt_related"));
        assert_eq!(related_id(&json!({ "contents": {} })), None);
    }

    #[test]
    fn the_related_page_reads_as_shelves() {
        let page = json!({ "contents": { "sectionListRenderer": { "contents": [
            shelf("You might also like", vec![song_row("Holy Roller", "vid12345678")]),
            shelf("Recommended playlists", vec![album_card("Mix", "VLRDCLAK5uy")]),
            { "musicDescriptionShelfRenderer": { "description": run("About the artist") } },
            shelf("Similar artists", vec![]),
        ] } } });
        let found = sections(&page);
        let titles: Vec<_> = found.iter().map(|section| section.title.as_str()).collect();
        assert_eq!(titles, ["You might also like", "Recommended playlists"]);
        assert!(matches!(&found[0].items[0], GenreItem::Track(_)));
    }

    #[tokio::test]
    #[ignore = "reads the Related tab of a song as a guest"]
    async fn guest_reads_a_related_tab() -> Result<()> {
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let found = related(&YtMusic::anonymous(), "dQw4w9WgXcQ").await?;
        let titles: Vec<_> = found
            .iter()
            .map(|section| format!("{} ({})", section.title, section.items.len()))
            .collect();
        println!("related: {titles:?}");
        assert!(!found.is_empty(), "the related tab has no shelves");
        Ok(())
    }

    #[tokio::test]
    #[ignore = "reads Explore, New releases and Charts as a guest"]
    async fn guest_reads_the_explore_pages() -> Result<()> {
        rustls::crypto::ring::default_provider()
            .install_default()
            .ok();
        let api = YtMusic::anonymous();
        for (name, found) in [
            ("explore", explore(&api).await?),
            ("new releases", new_releases(&api).await?),
            ("charts", charts(&api).await?),
        ] {
            let titles: Vec<_> = found
                .iter()
                .map(|section| format!("{} ({})", section.title, section.items.len()))
                .collect();
            println!("{name}: {titles:?}");
            assert!(!found.is_empty(), "{name} has no shelves");
        }
        Ok(())
    }
}
