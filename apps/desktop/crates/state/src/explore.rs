use std::rc::Rc;

use gpui::{Context, Entity, Task};
use music::{Album, GenreSection, SavedArtist, Track};

use crate::{Io, Session, SessionEvent, join};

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
        if self.loading || !self.sections.is_empty() {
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
            match (releases, charts) {
                (Err(error), Err(_)) => Err(error),
                (releases, charts) => Ok(releases
                    .unwrap_or_default()
                    .into_iter()
                    .chain(charts.unwrap_or_default())
                    .collect::<Vec<_>>()),
            }
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match crate::settled(loaded, cx) {
                    Ok(sections) => this.sections = Rc::new(sections),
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
            match (tracks, albums, artists) {
                (Err(error), Err(_), Err(_)) => Err(error),
                (tracks, albums, artists) => Ok((
                    tracks.unwrap_or_default(),
                    albums.unwrap_or_default(),
                    artists.unwrap_or_default(),
                )),
            }
        });
        self.task = Some(cx.spawn(async move |this, cx| {
            let loaded = join(request).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match crate::settled(loaded, cx) {
                    Ok((tracks, albums, artists)) => {
                        this.tracks = Rc::new(tracks);
                        this.albums = Rc::new(albums);
                        this.artists = Rc::new(artists);
                        this.loaded = true;
                    }
                    Err(reason) => this.error = Some(reason),
                }
                cx.notify();
            })
            .ok();
        }));
    }
}
