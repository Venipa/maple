use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use anyhow::Context as _;
use gpui::{AsyncApp, Context, Entity, SharedString, Task, WeakEntity};
use music::{Album, Fraction, GenreSection, SavedArtist, Track, UploadRefused};
use tokio::task::AbortHandle;

use crate::network::Reconnected;
use crate::{
    Io, Library, LibraryEvent, LibraryPart, Network, Outcome, Playback, Session, SessionEvent,
    Shelf, Toast, Toasts, join,
};

/// How many tracks' Related shelves are kept before the cache starts over.
const RELATED_KEPT: usize = 64;
/// How long a file that did not go up rests before each new try. After the last one it waits for
/// the next start.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
];
/// How long changes to playlists gather before the files left to upload are counted again.
const SETTLE: Duration = Duration::from_millis(300);
/// How often a file waiting for its place asks whether another playlist change is over.
const PLACE_RETRY: Duration = Duration::from_millis(300);
/// How often the progress of a file going up is drawn.
const PROGRESS: Duration = Duration::from_millis(250);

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

/// The file going up now, for whoever shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sending {
    pub name: SharedString,
    /// How much of it is sent, or `None` before it starts and while YouTube works on it.
    pub part: Option<f32>,
    /// The files still to go, this one included.
    pub left: usize,
}

/// Ends a request when it is dropped, which dropping its handle alone does not.
struct Stop(AbortHandle);

impl Drop for Stop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// The file going up. Dropping it stops the upload.
struct Going {
    id: String,
    name: SharedString,
    sent: Fraction,
    _stop: Stop,
    _work: Task<()>,
    _ticker: Task<()>,
}

/// A file that was tried and is still to go.
struct Rest {
    tries: usize,
    over: bool,
    _wake: Option<Task<()>>,
}

/// What the account uploaded to YouTube Music: songs, releases and artists. A guest has none.
/// Nothing is fetched until the Uploads tab calls `load`.
///
/// It also sends the files of the playlists that upload theirs, one after another, and puts each
/// into its place once YouTube lists it.
pub struct Uploads {
    tracks: Rc<Vec<Track>>,
    albums: Rc<Vec<Album>>,
    artists: Rc<Vec<SavedArtist>>,
    wanted: bool,
    loaded: bool,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    library: Entity<Library>,
    io: Io,
    task: Option<Task<()>>,
    /// The files still to upload, each with a playlist it is waited for in.
    queue: Vec<(String, Track)>,
    going: Option<Going>,
    rests: HashMap<String, Rest>,
    /// The files the listener cancelled. They go again at the next start, or once their switch
    /// was off and on.
    cancelled: HashSet<String>,
    /// Counts the files left to upload.
    counting: Option<Task<()>>,
}

impl Uploads {
    pub fn new(
        session: Entity<Session>,
        library: Entity<Library>,
        network: &Entity<Network>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn => {
                this.halt();
                if this.wanted {
                    this.clear();
                    this.fetch(cx);
                }
                this.count(cx);
            }
            SessionEvent::SignedOut => {
                this.halt();
                this.clear();
                cx.notify();
            }
            SessionEvent::WentOffline => {
                this.going = None;
                cx.notify();
            }
            SessionEvent::Reconnected | SessionEvent::LocalChanged => this.count(cx),
        })
        .detach();
        cx.subscribe(network, |this, _, _: &Reconnected, cx| this.count(cx))
            .detach();
        cx.subscribe(&library, |this, _, event, cx| match event {
            LibraryEvent::TrackAdded { .. }
            | LibraryEvent::TrackDropped { .. }
            | LibraryEvent::PlaylistChanged(_)
            | LibraryEvent::PlaylistMoved { .. }
            | LibraryEvent::PlaylistGone(_) => this.count(cx),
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
            library,
            io,
            task: None,
            queue: Vec::new(),
            going: None,
            rests: HashMap::new(),
            cancelled: HashSet::new(),
            counting: None,
        }
    }

    /// The file going up now, or `None` while none is.
    pub fn sending(&self) -> Option<Sending> {
        let going = self.going.as_ref()?;
        Some(Sending {
            name: going.name.clone(),
            part: going.sent.get().filter(|part| *part < 1.),
            left: self.ready().len().max(1),
        })
    }

    /// Stops the file going up and every file waiting behind it, until the next start.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.cancelled
            .extend(self.queue.iter().filter_map(|(_, file)| file.id.clone()));
        self.going = None;
        cx.notify();
    }

    /// Forgets everything about files to upload, as when the account changes.
    fn halt(&mut self) {
        self.counting = None;
        self.going = None;
        self.queue.clear();
        self.rests.clear();
        self.cancelled.clear();
    }

    /// The files that can go now, each once, in the order they go.
    fn ready(&self) -> Vec<&Track> {
        let mut seen = HashSet::new();
        self.queue
            .iter()
            .map(|(_, file)| file)
            .filter(|file| {
                file.id.as_deref().is_some_and(|id| {
                    !self.cancelled.contains(id)
                        && self.rests.get(id).is_none_or(|rest| rest.over)
                        && seen.insert(id)
                })
            })
            .collect()
    }

    /// Asks again which files are left to upload. One that is no longer among them stops.
    fn count(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        if !session.authenticated() || !session.capabilities().file_uploads || Network::lost(cx) {
            return;
        }
        let Some(client) = session.client() else {
            return;
        };
        let io = self.io.clone();
        self.counting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            let waiting = join(io.spawn(async move { client.waiting_uploads().await })).await;
            this.update(cx, |this, cx| match waiting {
                Ok(waiting) => this.counted(waiting, cx),
                Err(error) => {
                    log::warn!("uploads: cannot tell which files are left: {error:#}");
                    crate::noted(&error, cx);
                }
            })
            .ok();
        }));
    }

    fn counted(&mut self, waiting: Vec<(String, Track)>, cx: &mut Context<Self>) {
        let idle = self.ready().is_empty();
        let library = self.library.read(cx);
        let (shelf, part) = (Shelf::Streaming, LibraryPart::Playlists);
        let listed = library.state(shelf).ready().is_some()
            && !library.loading(shelf, part)
            && !library.part_failed(shelf, part);
        self.queue = waiting;
        // a playlist deleted on the phone has no place left to put a file
        self.queue
            .retain(|(playlist, _)| !listed || library.playlist(playlist).is_some());
        let left: HashSet<String> = self
            .queue
            .iter()
            .filter_map(|(_, file)| file.id.clone())
            .collect();
        self.cancelled.retain(|id| left.contains(id));
        self.rests.retain(|id, _| left.contains(id));
        if self
            .going
            .as_ref()
            .is_some_and(|going| !left.contains(&going.id))
        {
            self.going = None;
        }
        let fresh = self
            .ready()
            .iter()
            .filter(|file| {
                file.id
                    .as_ref()
                    .is_some_and(|id| !self.rests.contains_key(id))
            })
            .count();
        if idle && fresh > 0 {
            Toasts::post(
                Toast::new(Outcome::Info, "toast-files-uploading").count(fresh),
                cx,
            );
        }
        self.next(cx);
        cx.notify();
    }

    /// Sends the next file, unless one is on its way.
    fn next(&mut self, cx: &mut Context<Self>) {
        if self.going.is_some() || Network::lost(cx) {
            return;
        }
        let Some((id, name)) = self
            .ready()
            .first()
            .and_then(|file| Some((file.id.clone()?, SharedString::from(file.name.clone()))))
        else {
            return;
        };
        let Some(client) = self.session.read(cx).client() else {
            return;
        };
        let sent = Fraction::default();
        let request = self.io.spawn({
            let (id, sent) = (id.clone(), sent.clone());
            async move { client.upload_file(&id, sent).await }
        });
        let stop = Stop(request.abort_handle());
        let file = id.clone();
        let work = cx.spawn(async move |this, cx| {
            let went = match join(request).await {
                Ok(()) => Self::place(&this, &file, cx).await,
                Err(error) => Err(error),
            };
            this.update(cx, |this, cx| this.went(file, went, cx)).ok();
        });
        let ticker = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        });
        self.going = Some(Going {
            id,
            name,
            sent,
            _stop: stop,
            _work: work,
            _ticker: ticker,
        });
        cx.notify();
    }

    /// Puts a file that is up into its place in every playlist waiting for it, each as a change
    /// of its own that waits its turn.
    async fn place(this: &WeakEntity<Self>, file: &str, cx: &mut AsyncApp) -> anyhow::Result<()> {
        let playlists: Vec<String> = this.update(cx, |this, _| {
            this.queue
                .iter()
                .filter(|(_, waiting)| waiting.id.as_deref() == Some(file))
                .map(|(playlist, _)| playlist.clone())
                .collect()
        })?;
        let mut outcome = Ok(());
        for playlist in playlists {
            let placed = loop {
                let asked = this.update(cx, |this, cx| {
                    this.library
                        .update(cx, |library, cx| library.place_upload(&playlist, file, cx))
                })?;
                match asked {
                    Some(placed) => break placed.await,
                    None => cx.background_executor().timer(PLACE_RETRY).await,
                }
            };
            if let Err(error) = placed.context("the change was turned away").flatten() {
                outcome = Err(error);
            }
        }
        outcome
    }

    /// Settles a try. The file rests either way and leaves the list with the next count, so one
    /// that is still to go after it went up is not sent in circles.
    fn went(&mut self, id: String, went: anyhow::Result<()>, cx: &mut Context<Self>) {
        let name = self.going.take().map(|going| going.name);
        let mut lost = false;
        let mut failed = false;
        match &went {
            // the tab lists the new upload the next time it opens
            Ok(()) => self.loaded = false,
            Err(error) => {
                log::warn!("uploads: a file did not go up: {error:#}");
                crate::noted(error, cx);
                lost = Network::lost(cx);
                failed = error.is::<UploadRefused>();
            }
        }
        if !lost {
            let tries = self.rests.get(&id).map_or(0, |rest| rest.tries) + 1;
            let wake = RETRIES.get(tries - 1).filter(|_| !failed).map(|after| {
                let id = id.clone();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(*after).await;
                    this.update(cx, |this, cx| {
                        if let Some(rest) = this.rests.get_mut(&id) {
                            rest.over = true;
                        }
                        this.next(cx);
                    })
                    .ok();
                })
            });
            failed |= went.is_err() && wake.is_none();
            self.rests.insert(
                id,
                Rest {
                    tries,
                    over: false,
                    _wake: wake,
                },
            );
        }
        if failed && let Some(name) = name {
            Toasts::about(Outcome::Failed, "toast-file-upload-failed", name, cx);
        }
        self.next(cx);
        self.count(cx);
        cx.notify();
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
