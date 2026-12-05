use std::collections::HashMap;
use std::rc::Rc;

use gpui::{Context, Entity, Task};
use music::{Album, GenreSection, SavedArtist, Track};

use crate::{Io, Playback, Session, SessionEvent, join};

/// How many tracks' Related shelves are kept before the cache starts over.
const RELATED_KEPT: usize = 64;

/// The New releases and Charts shelves of the Explore page. Nothing is fetched until the page
/// calls `load`, and a sign-in fetches them again only after that.
pub struct Explore {
    sections: Rc<Vec<GenreSection>>,
    wanted: bool,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    io: Io,
    task: Option<Task<()>>,
}

impl Explore {
    pub fn new(session: Entity<Session>, io: Io, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn if this.wanted => this.reload(cx),
            SessionEvent::SignedOut => {
                this.clear();
                cx.notify();
            }
            _ => {}
        })
        .detach();

        Self {
            sections: Rc::new(Vec::new()),
            wanted: false,
            loading: false,
            error: None,
            session,
            io,
            task: None,
        }
    }

    pub fn sections(&self) -> Rc<Vec<GenreSection>> {
        self.sections.clone()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Fetches the shelves unless they are loaded or loading.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.wanted = true;
        // A partial result with an error is fetched again on the next visit.
        if self.loading || (!self.sections.is_empty() && self.error.is_none()) {
            return;
        }
        self.fetch(cx);
    }

    /// Drops the shelves and fetches them again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.clear();
        self.fetch(cx);
    }

    fn clear(&mut self) {
        self.task = None;
        self.sections = Rc::new(Vec::new());
        self.loading = false;
        self.error = None;
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.session.read(cx).client() else {
            return;
        };
        self.loading = true;
        self.error = None;
        cx.notify();

        let request = self.io.spawn(async move {
            let (releases, charts) = futures::join!(client.new_releases(), client.charts());
            // Whatever part arrived is kept for display; a failed part is reported beside it.
            let mut failed = None;
            let mut sections = Vec::new();
            for part in [releases, charts] {
                match part {
                    Ok(part) => sections.extend(part),
                    Err(error) => failed = Some(error),
                }
            }
            Ok((sections, failed))
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match crate::settled(loaded, cx) {
                    Ok((sections, failed)) => {
                        this.sections = Rc::new(sections);
                        this.error = failed.map(|error| crate::blamed(&error, cx));
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

/// What the account uploaded to YouTube Music: songs, releases and artists. A guest has none.
/// Nothing is fetched until the Uploads tab calls `load`.
pub struct Uploads {
    tracks: Rc<Vec<Track>>,
    albums: Rc<Vec<Album>>,
    artists: Rc<Vec<SavedArtist>>,
    wanted: bool,
    loaded: bool,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    io: Io,
    task: Option<Task<()>>,
}

impl Uploads {
    pub fn new(session: Entity<Session>, io: Io, cx: &mut Context<Self>) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn if this.wanted => {
                this.clear();
                this.fetch(cx);
            }
            SessionEvent::SignedOut => {
                this.clear();
                cx.notify();
            }
            _ => {}
        })
        .detach();

        Self {
            tracks: Rc::new(Vec::new()),
            albums: Rc::new(Vec::new()),
            artists: Rc::new(Vec::new()),
            wanted: false,
            loaded: false,
            loading: false,
            error: None,
            session,
            io,
            task: None,
        }
    }

    pub fn tracks(&self) -> Rc<Vec<Track>> {
        self.tracks.clone()
    }

    pub fn albums(&self) -> Rc<Vec<Album>> {
        self.albums.clone()
    }

    pub fn artists(&self) -> Rc<Vec<SavedArtist>> {
        self.artists.clone()
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.albums.is_empty() && self.artists.is_empty()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Fetches the uploads unless they are loaded or loading. A guest has no account to ask, so
    /// nothing is fetched and the lists stay empty.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.wanted = true;
        if self.loading || self.loaded {
            return;
        }
        self.fetch(cx);
    }

    fn clear(&mut self) {
        self.task = None;
        self.tracks = Rc::new(Vec::new());
        self.albums = Rc::new(Vec::new());
        self.artists = Rc::new(Vec::new());
        self.loaded = false;
        self.loading = false;
        self.error = None;
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        if !session.authenticated() {
            return;
        }
        let Some(client) = session.client() else {
            return;
        };
        self.loading = true;
        self.error = None;
        cx.notify();

        let request = self.io.spawn(async move {
            let (tracks, albums, artists) = futures::join!(
                client.uploaded_tracks(),
                client.uploaded_albums(),
                client.uploaded_artists()
            );
            // Whatever part arrived is kept for display; a failed part is reported beside it.
            let mut failed = None;
            let mut keep = |error| failed = Some(error);
            let tracks = tracks.map_err(&mut keep).unwrap_or_default();
            let albums = albums.map_err(&mut keep).unwrap_or_default();
            let artists = artists.map_err(&mut keep).unwrap_or_default();
            Ok((tracks, albums, artists, failed))
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match crate::settled(loaded, cx) {
                    Ok((tracks, albums, artists, failed)) => {
                        this.tracks = Rc::new(tracks);
                        this.albums = Rc::new(albums);
                        this.artists = Rc::new(artists);
                        this.loaded = failed.is_none();
                        this.error = failed.map(|error| crate::blamed(&error, cx));
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}

/// The Related shelves of the playing track: songs, playlists and artists like it. Nothing is
/// fetched until the Related tab calls `load`; from then on a new track fetches its own, once
/// per track id. A local file has none.
pub struct Related {
    /// The track the shelves are for, while one with an id plays.
    track: Option<String>,
    cache: HashMap<String, Rc<Vec<GenreSection>>>,
    wanted: bool,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    playback: Entity<Playback>,
    io: Io,
    task: Option<Task<()>>,
}

impl Related {
    pub fn new(
        session: Entity<Session>,
        playback: Entity<Playback>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn if this.wanted => {
                this.clear();
                this.follow(cx);
            }
            SessionEvent::SignedOut => {
                this.clear();
                cx.notify();
            }
            _ => {}
        })
        .detach();
        cx.observe(&playback, |this, _, cx| {
            if this.wanted {
                this.follow(cx);
            }
        })
        .detach();

        Self {
            track: None,
            cache: HashMap::new(),
            wanted: false,
            loading: false,
            error: None,
            session,
            playback,
            io,
            task: None,
        }
    }

    /// The shelves of the playing track, empty until they arrive.
    pub fn sections(&self) -> Rc<Vec<GenreSection>> {
        self.track
            .as_ref()
            .and_then(|id| self.cache.get(id))
            .cloned()
            .unwrap_or_default()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// Starts following the playing track, fetching its shelves unless they are held.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.wanted = true;
        self.follow(cx);
    }

    /// Fetches the playing track's shelves again, past what is held.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.track.take() {
            self.cache.remove(&id);
        }
        self.follow(cx);
    }

    fn clear(&mut self) {
        self.task = None;
        self.track = None;
        self.cache.clear();
        self.loading = false;
        self.error = None;
    }

    /// Moves to the playing track, fetching its shelves when they are neither held nor coming.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let playing = self
            .playback
            .read(cx)
            .track()
            .and_then(|track| track.id.clone())
            .filter(|id| !music::is_local_id(id));
        if playing == self.track {
            return;
        }
        self.track = playing.clone();
        self.task = None;
        self.loading = false;
        self.error = None;
        cx.notify();
        let Some(id) = playing else {
            return;
        };
        if self.cache.contains_key(&id) {
            return;
        }
        let Some(client) = self.session.read(cx).client() else {
            return;
        };
        self.loading = true;

        let wanted = id.clone();
        let request = self.io.spawn(async move { client.related(&wanted).await });
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match crate::settled(loaded, cx) {
                    Ok(sections) => {
                        // shortcut: drops every entry at the cap, fine for a session's listening
                        if this.cache.len() >= RELATED_KEPT {
                            this.cache.clear();
                        }
                        this.cache.insert(id, Rc::new(sections));
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}
