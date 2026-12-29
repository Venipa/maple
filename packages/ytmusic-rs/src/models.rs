use std::time::Duration;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Thumbnail {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

/// One chip of a page's chip cloud, such as a mood on the home feed: its label and the browse
/// `params` that ask the same page again narrowed to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chip {
    pub title: String,
    pub params: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ArtistRef {
    pub name: String,
    pub id: Option<String>,
    /// True when the credit links to a plain YouTube channel and not an artist page, as on covers,
    /// edits and reactions anyone can upload.
    #[serde(default)]
    pub channel: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AlbumRef {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TrackKind {
    #[default]
    Song,
    Video,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Track {
    pub video_id: Option<String>,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration: Option<Duration>,
    pub thumbnails: Vec<Thumbnail>,
    pub explicit: bool,
    pub available: bool,
    pub kind: TrackKind,
    pub set_video_id: Option<String>,
    pub liked: Option<bool>,
    pub views: Option<String>,
}

impl Track {
    pub fn is_video(&self) -> bool {
        matches!(self.kind, TrackKind::Video)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AlbumKind {
    Album,
    Single,
    Ep,
    Compilation,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Album {
    pub browse_id: String,
    pub playlist_id: Option<String>,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub kind: AlbumKind,
    pub year: Option<i32>,
    pub track_count: Option<u32>,
    pub thumbnails: Vec<Thumbnail>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AlbumDetail {
    pub album: Album,
    pub description: Option<String>,
    pub duration_text: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Playlist {
    pub id: String,
    pub title: String,
    pub author: Option<String>,
    pub owned: bool,
    pub public: Option<bool>,
    pub track_count: Option<u32>,
    pub thumbnails: Vec<Thumbnail>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlaylistDetail {
    pub playlist: Playlist,
    pub public: bool,
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
}

impl PlaylistDetail {
    /// Whether the header counts more songs than a whole read listed. The count trails every
    /// change by a second or two, so only a second look some seconds later means anything.
    pub fn short(&self) -> bool {
        self.playlist
            .track_count
            .is_some_and(|count| self.tracks.len() < count as usize)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PlaylistPage {
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Artist {
    pub browse_id: String,
    pub name: String,
    pub description: Option<String>,
    pub subscribers: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
    pub top_tracks: Vec<Track>,
    /// The ranked playlist linked by the top songs shelf. YouTube limits its length, and
    /// pages without a linked playlist leave this absent.
    #[serde(default)]
    pub songs: Option<String>,
    pub albums: Vec<Album>,
    pub singles: Vec<Album>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub name: String,
    pub email: Option<String>,
    pub thumbnails: Vec<Thumbnail>,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Identity {
    pub profile: Profile,
    pub page_id: Option<String>,
}

impl Identity {
    pub fn key(&self) -> String {
        match (&self.page_id, &self.profile.email) {
            (Some(page), _) => page.clone(),
            (None, Some(handle)) => handle.clone(),
            (None, None) => self.profile.name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AudioFormat {
    pub itag: u32,
    pub url: String,
    pub mime: String,
    pub codec: String,
    pub bitrate: u32,
    pub duration: Option<Duration>,
    pub content_length: Option<u64>,
    pub loudness_db: Option<f32>,
    pub user_agent: &'static str,
}

/// A DASH video-only stream, deciphered and ready to fetch. Its sound is a separate audio
/// stream. The ranges are YouTube's own, inclusive at both ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoFormat {
    pub itag: u32,
    pub url: String,
    pub mime: String,
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub bitrate: u32,
    pub content_length: Option<u64>,
    /// Where the header (`moov`, or the webm `EBML` + `Tracks`) sits.
    pub init_range: Option<(u64, u64)>,
    /// Where the segment index (`sidx`, or the webm `Cues`) sits.
    pub index_range: Option<(u64, u64)>,
    pub user_agent: &'static str,
}

/// The two halves YouTube Music links for its Song | Video switch: the album recording
/// (`MUSIC_VIDEO_TYPE_ATV`) and its music video. Either id plays with its own sound.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counterpart {
    pub song_id: String,
    pub video_id: String,
}

pub fn best_thumbnail(thumbnails: &[Thumbnail]) -> Option<&Thumbnail> {
    thumbnails.iter().max_by_key(|t| t.width)
}
