use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, Task};
use music::{GenreItem, GenreSection, HomeChip, HomeFeed, MusicApi, Track};

use crate::{Io, Library, LibraryPart, LibraryState, Network, Session, SessionEvent, Shelf, join};

const GROUP_SIZE: usize = 10;
const LIMIT: usize = GROUP_SIZE * 3;
/// How long to wait before asking for the feed again after nothing of it arrived, per try;
/// a provider that answers 503 for a moment is usually back by the second one.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(3),
    Duration::from_secs(10),
    Duration::from_secs(30),
];

/// How old a feed may grow before it is fetched again by itself, and how often that is checked.
/// The new feed changes nothing in view: what the page shows stays until the user leaves it.
const STALE: Duration = Duration::from_secs(30 * 60);
const STALE_CHECK: Duration = Duration::from_secs(5 * 60);

/// How many rows Quick picks holds at most: the provider's own recent items first, then its
/// picks up to here.
const PICKS_LIMIT: usize = 30;

/// How many of the provider's recent items lead Quick picks at most, whatever the provider
/// lists.
const RECENT_LIMIT: usize = 10;

/// What the feed is filed under in the cache, behind the provider's slug. The library drops
/// everything under that slug when the account signs out, this included.
const KEPT: &str = "home";

/// What the home feed is narrowed to: nothing, the files on this computer, or one of the
/// provider's mood chips by its params.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum HomeFilter {
    #[default]
    All,
    Local,
    Chip(String),
}

pub struct Home {
    library: Entity<Library>,
    session: Entity<Session>,
    io: Io,
    cache: storage::Cache,
    /// Whether what is on the page is the last run's feed. It stays until this run's has come
    /// whole and then gives way to it in one go, as the library's shelves do.
    primed: bool,
    /// Reads the last run's feed back at launch.
    priming: Task<()>,
    /// What the provider listed as played lately, as it came.
    recent: Rc<Vec<GenreItem>>,
    /// The tracks that follow the recent ones: the provider's Quick picks, or a mix from the
    /// library when the provider has none.
    picks: Rc<Vec<Track>>,
    /// `picks` without the tracks in `recent`, up to `PICKS_LIMIT`, which is what the page
    /// draws as Quick picks.
    quick_picks: Rc<Vec<GenreItem>>,
    picks_seed: u64,
    sections: Rc<Vec<GenreSection>>,
    /// The mood chips of the unnarrowed feed, kept while a filter is chosen so the row holds.
    chips: Rc<Vec<HomeChip>>,
    filter: HomeFilter,
    feeding: bool,
    /// Why the last fetch brought nothing, kept until a lot lands.
    error: Option<String>,
    /// How many fetches have ended with no feed at all since the last sign-in.
    failures: usize,
    /// Whether the home page is on screen. While it is, a lot may add to the page but never
    /// change what is already drawn, so nothing jumps under the user's eyes.
    visible: bool,
    /// The last lot that would have changed something on screen, kept whole for the moment
    /// the page is out of sight.
    pending: Option<HomeFeed>,
    task: Option<Task<()>>,
    naming: Option<Task<()>>,
    /// When the last fetch that brought a feed ended, so a stale one is fetched again.
    fed_at: Option<Instant>,
    /// Checks every `STALE_CHECK` whether the feed has gone stale.
    _freshening: Task<()>,
}

impl Home {
    pub fn new(
        library: Entity<Library>,
        session: Entity<Session>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        let picks_seed = fastrand::u64(..);

        cx.subscribe(&session, |this, _, event, cx| match event {
            // What the last run left stays up while this run's feed is on its way.
            SessionEvent::SignedIn if this.primed => this.feed(cx),
            SessionEvent::SignedIn => this.reload(cx),
            SessionEvent::SignedOut => {
                this.priming = Task::ready(());
                this.clear();
                this.chips = Rc::new(Vec::new());
                this.filter = HomeFilter::All;
                cx.notify();
            }
            SessionEvent::LocalChanged => {
                if this.is_local(cx) {
                    this.reload(cx);
                }
            }
            SessionEvent::Reconnected | SessionEvent::WentOffline => {}
        })
        .detach();

        cx.observe(&library, |this, _, cx| this.mix(cx)).detach();
        // A restore that ends offline sends no event of its own, and Quick picks wait for it.
        cx.observe(&session, |this, session, cx| {
            // With no account to fetch from, nothing is coming to replace the last run's feed.
            if this.primed && !session.read(cx).is_pending() && session.read(cx).client().is_none()
            {
                this.clear();
            }
            this.mix(cx);
            cx.notify();
        })
        .detach();

        let cache = storage::Cache::standard();
        let priming = Self::prime(&session, &io, &cache, cx);
        let mut home = Self {
            library,
            session,
            priming,
            io,
            cache,
            primed: false,
            recent: Rc::new(Vec::new()),
            picks: Rc::new(Vec::new()),
            quick_picks: Rc::new(Vec::new()),
            picks_seed,
            sections: Rc::new(Vec::new()),
            chips: Rc::new(Vec::new()),
            filter: HomeFilter::All,
            feeding: false,
            error: None,
            failures: 0,
            visible: false,
            pending: None,
            task: None,
            naming: None,
            fed_at: None,
            _freshening: cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(STALE_CHECK).await;
                    if this.update(cx, |this, cx| this.freshen(cx)).is_err() {
                        return;
                    }
                }
            }),
        };
        home.feed(cx);
        home
    }

    /// Puts the last run's feed on the page while the account is still being restored, so a
    /// launch shows shelves before the provider has answered.
    fn prime(
        session: &Entity<Session>,
        io: &Io,
        cache: &storage::Cache,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let Some(provider) = session.read(cx).provider_slug() else {
            return Task::ready(());
        };
        let (io, cache) = (io.clone(), cache.clone());
        cx.spawn(async move |this, cx| {
            let read = io.spawn_blocking(move || {
                cache.read(&format!("{provider}/{KEPT}"), |value| {
                    serde_json::from_str::<HomeFeed>(value)
                })
            });
            let feed = match read.await {
                Ok(Ok(Some(Ok(feed)))) => feed,
                Ok(Ok(None)) | Err(_) => return,
                Ok(Ok(Some(Err(error)))) => {
                    return log::debug!("home: the kept feed no longer parses: {error}");
                }
                Ok(Err(error)) => return log::warn!("home: cannot read the kept feed: {error:#}"),
            };
            this.update(cx, |this, cx| {
                let session = this.session.read(cx);
                // An account that is offline by now has nothing to play these from.
                let coming = session.is_pending() || session.client().is_some();
                let untouched = this.sections.is_empty() && this.recent.is_empty();
                if coming && untouched && this.filter == HomeFilter::All && !this.is_local(cx) {
                    this.take(feed, cx);
                    this.primed = true;
                    cx.notify();
                }
            })
            .ok();
        })
    }

    /// Files the whole feed for the next launch to open with. Only the streaming account's
    /// unnarrowed one, since that is what a launch asks for.
    fn keep(&self, feed: HomeFeed, cx: &App) {
        let Some(provider) = self.session.read(cx).provider_slug() else {
            return;
        };
        if self.filter != HomeFilter::All || self.is_local(cx) || feed.sections.is_empty() {
            return;
        }
        let cache = self.cache.clone();
        drop(self.io.spawn_blocking(move || {
            let kept = serde_json::to_string(&feed)
                .map_err(anyhow::Error::from)
                .and_then(|value| {
                    cache.write(
                        &format!("{provider}/{KEPT}"),
                        &value,
                        crate::snapshot::stamp(),
                    )
                });
            if let Err(error) = kept {
                log::warn!("home: cannot keep the feed: {error:#}");
            }
        }));
    }

    pub fn sections(&self) -> Rc<Vec<GenreSection>> {
        self.sections.clone()
    }

    pub fn is_feeding(&self) -> bool {
        self.feeding
    }

    /// The mood chips the provider offers, empty without an account.
    pub fn chips(&self) -> Rc<Vec<HomeChip>> {
        self.chips.clone()
    }

    pub fn filter(&self) -> &HomeFilter {
        &self.filter
    }

    /// Narrows the feed to `filter` and loads it again; choosing the one in place does nothing.
    pub fn select(&mut self, filter: HomeFilter, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter;
        self.reload(cx);
    }

    /// What the provider listed as played lately, the way it came, up to `RECENT_LIMIT`.
    pub fn recent(&self) -> Rc<Vec<GenreItem>> {
        self.recent.clone()
    }

    /// Why the page is empty, when the feed failed rather than came back empty. Nothing while
    /// a fetch is in flight or the page has anything to draw, Quick picks mixed from the library
    /// included, so the failure only shows where there is nothing else.
    pub fn error(&self) -> Option<&str> {
        match self.feeding
            || !self.sections.is_empty()
            || !self.quick_picks.is_empty()
            || !self.recent.is_empty()
        {
            true => None,
            false => self.error.as_deref(),
        }
    }

    /// Asks for the feed again after a failure, with the pauses between tries started over.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        self.task = None;
        self.feed(cx);
    }

    fn client(&self, cx: &App) -> Option<Arc<dyn MusicApi>> {
        let session = self.session.read(cx);
        // with no folder the local library holds only playlists, which make no feed
        let files = session
            .local_client()
            .filter(|_| !session.local_paths().is_empty());
        match self.filter == HomeFilter::Local || session.guest() {
            true => files.or_else(|| session.client()),
            false => session.client(),
        }
    }

    fn shelf(&self, cx: &App) -> Shelf {
        let session = self.session.read(cx);
        if session.guest() || self.filter == HomeFilter::Local {
            Shelf::Local
        } else {
            Shelf::Streaming
        }
    }

    pub fn is_local(&self, cx: &App) -> bool {
        self.shelf(cx) == Shelf::Local
    }

    fn clear(&mut self) {
        self.task = None;
        self.naming = None;
        self.primed = false;
        self.recent = Rc::new(Vec::new());
        self.picks = Rc::new(Vec::new());
        self.quick_picks = Rc::new(Vec::new());
        self.sections = Rc::new(Vec::new());
        self.feeding = false;
        self.error = None;
        self.failures = 0;
        self.pending = None;
        self.fed_at = None;
    }

    /// Drops the feed and asks the provider for it again, showing the loading shelves meanwhile.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.clear();
        self.feed(cx);
        cx.notify();
    }

    /// Fetches the feed again from the provider and refreshes the library shelf it mixes Quick
    /// picks from. The page shows its loading shelves until the new feed lands.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let shelf = self.shelf(cx);
        self.library
            .update(cx, |library, cx| library.refresh(shelf, cx));
        self.reload(cx);
    }

    pub fn feed(&mut self, cx: &mut Context<Self>) {
        if self.feeding || !(self.primed || self.sections.is_empty()) {
            return;
        }
        self.fetch(cx);
    }

    /// Fetches a feed that has gone stale again, keeping the shelves up meanwhile. An empty
    /// feed is left to `feed` and its retries.
    fn freshen(&mut self, cx: &mut Context<Self>) {
        let stale = self.fed_at.is_some_and(|at| at.elapsed() >= STALE);
        if stale && !self.feeding && !self.sections.is_empty() {
            log::debug!("home: the feed is stale, fetching it again");
            self.fetch(cx);
        }
    }

    /// Asks the provider for the feed, each lot landing as `land` allows.
    fn fetch(&mut self, cx: &mut Context<Self>) {
        let Some(client) = self.client(cx) else {
            return;
        };

        self.feeding = true;
        self.error = None;
        let io = self.io.clone();
        let chip = match &self.filter {
            HomeFilter::Chip(params) => Some(params.clone()),
            _ => None,
        };
        self.task = Some(cx.spawn(async move |this, cx| {
            let opened =
                join(io.spawn(async move { client.home_paged(chip.as_deref()).await })).await;
            let mut feed = match opened {
                Ok(feed) => feed,
                Err(error) => {
                    log::warn!("home: cannot load the feed: {error:#}");
                    this.update(cx, |this, cx| {
                        this.error = Some(crate::blamed(&error, cx));
                        this.fed(cx);
                    })
                    .ok();
                    return;
                }
            };

            // Every lot is the whole feed so far, so each one replaces the last on the page.
            let mut whole = None;
            while let Some(lot) = feed.recv().await {
                whole = lot.as_ref().ok().cloned();
                let landed = this.update(cx, |this, cx| {
                    match lot {
                        Ok(feed) => this.land(feed, cx),
                        Err(error) => {
                            log::warn!("home: cannot load the feed: {error:#}");
                            this.error = Some(crate::blamed(&error, cx));
                        }
                    }
                    cx.notify();
                });
                if landed.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| {
                if let Some(feed) = whole {
                    if this.primed {
                        this.take(feed.clone(), cx);
                    }
                    this.keep(feed, cx);
                }
                this.fed(cx)
            })
            .ok();
        }));
    }

    /// Puts a lot on the page. With the page in view only what is missing lands: a shelf
    /// already drawn keeps its rows even when the lot has other ones for it, Quick picks may
    /// only grow at their end, and the lot is kept whole to land once the page is out of
    /// sight. Out of sight, the lot lands as it is.
    fn land(&mut self, feed: HomeFeed, cx: &mut Context<Self>) {
        self.error = None;
        Network::reached(cx);
        if self.primed {
            return;
        }
        if !self.visible {
            self.pending = None;
            self.take(feed, cx);
            return;
        }

        let mut held = false;
        let mut sections = pruned(&feed.sections);
        for section in &mut sections {
            let shown = self
                .sections
                .iter()
                .find(|shown| shown.title == section.title);
            if let Some(shown) = shown.filter(|shown| shown.items != section.items) {
                *section = shown.clone();
                held = true;
            }
        }
        let grown = feed.listen_again.starts_with(&self.recent);
        let listen_again = match grown {
            true => feed.listen_again.clone(),
            false => self.recent.as_ref().clone(),
        };
        let quick_picks = feed
            .quick_picks
            .clone()
            .filter(|picks| picks.starts_with(&self.picks));
        held |= !grown || (feed.quick_picks.is_some() && quick_picks.is_none());
        let chips = feed.chips.clone();

        self.pending = held.then_some(feed);
        self.take(
            HomeFeed {
                listen_again,
                quick_picks,
                sections,
                chips,
            },
            cx,
        );
    }

    /// Puts a lot on the page as it is.
    fn take(&mut self, feed: HomeFeed, cx: &mut Context<Self>) {
        self.primed = false;
        let mut recent = feed.listen_again;
        recent.truncate(RECENT_LIMIT);
        self.recent = Rc::new(recent);
        if let Some(quick_picks) = feed.quick_picks {
            self.picks = Rc::new(quick_picks);
        }
        self.merge();
        self.sections = Rc::new(pruned(&feed.sections));
        if self.filter == HomeFilter::All && !feed.chips.is_empty() {
            self.chips = Rc::new(feed.chips);
        }
        self.name_playlists(feed.sections, cx);
    }

    /// Rebuilds what the page draws as Quick picks: the picks that are not among the recent
    /// items already, since the page shows those on their own, up to `PICKS_LIMIT`.
    fn merge(&mut self) {
        let mut quick_picks = Vec::new();
        let played: HashSet<&str> = self
            .recent
            .iter()
            .filter_map(|item| match item {
                GenreItem::Track(track) => track.id.as_deref(),
                _ => None,
            })
            .collect();
        let room = PICKS_LIMIT.saturating_sub(quick_picks.len());
        let picks: Vec<GenreItem> = self
            .picks
            .iter()
            .filter(|track| track.id.as_deref().is_none_or(|id| !played.contains(id)))
            .take(room)
            .cloned()
            .map(GenreItem::Track)
            .collect();
        quick_picks.extend(picks);
        quick_picks.truncate(PICKS_LIMIT);
        self.quick_picks = Rc::new(quick_picks);
    }

    /// Tells the feed whether the home page is on screen. Leaving it lands whatever was held
    /// back while it was, so the page comes back changed rather than changing in view.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            return;
        }
        if let Some(pending) = self.pending.take() {
            self.take(pending, cx);
            cx.notify();
        }
    }

    /// The end of a fetch. One that brought nothing is tried again after a `RETRIES` pause,
    /// since a provider's home is the kind of call that fails for a moment and then works.
    fn fed(&mut self, cx: &mut Context<Self>) {
        self.feeding = false;
        self.mix(cx);
        if self.primed || (self.sections.is_empty() && self.recent.is_empty()) {
            if let Some(&after) = RETRIES.get(self.failures) {
                self.failures += 1;
                self.task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(after).await;
                    this.update(cx, |this, cx| this.feed(cx)).ok();
                }));
            }
        } else {
            self.failures = 0;
            self.fed_at = Some(Instant::now());
        }
        cx.notify();
    }

    fn name_playlists(&mut self, sections: Vec<GenreSection>, cx: &mut Context<Self>) {
        if !sections
            .iter()
            .any(|section| section.items.iter().any(blank))
        {
            return;
        }
        let Some(client) = self.client(cx) else {
            return;
        };

        let io = self.io.clone();
        self.naming = Some(cx.spawn(async move |this, cx| {
            let named = io
                .spawn(async move { client.name_home_playlists(sections).await })
                .await;
            let Ok(named) = named else {
                return;
            };

            this.update(cx, |this, cx| {
                this.sections = Rc::new(named);
                cx.notify();
            })
            .ok();
        }));
    }

    /// What the page draws as Quick picks: the provider's picks, or the library mix in their
    /// place, without what it listed as played lately, up to `PICKS_LIMIT` rows.
    pub fn quick_picks(&self) -> Rc<Vec<GenreItem>> {
        self.quick_picks.clone()
    }

    /// Whether Quick picks are still on their way: the account is still being restored, the
    /// feed is in flight and nothing of it has landed yet, or the library the picks would
    /// otherwise be mixed from is.
    pub fn is_loading(&self, cx: &App) -> bool {
        let shelf = self.shelf(cx);
        self.session.read(cx).is_pending()
            || (self.feeding && self.quick_picks.is_empty())
            || self.library.read(cx).loading(shelf, LibraryPart::Tracks)
    }

    /// Mixes picks from the library, but only in place of a provider's that never came: not
    /// while the account is still being restored or the feed is in flight, and never over picks
    /// already there. A signed-out run has no feed, so it mixes as soon as the library is ready.
    fn mix(&mut self, cx: &mut Context<Self>) {
        let narrowed = matches!(self.filter, HomeFilter::Chip(_));
        if narrowed || self.feeding || !self.picks.is_empty() || self.session.read(cx).is_pending()
        {
            return;
        }
        let shelf = self.shelf(cx);
        let ready = matches!(self.library.read(cx).state(shelf), LibraryState::Ready(_));
        if !ready {
            return;
        }
        self.picks = picks(&self.library, shelf, self.picks_seed, cx);
        self.merge();
        cx.notify();
    }
}

fn blank(item: &GenreItem) -> bool {
    match item {
        GenreItem::Playlist(playlist) => playlist.name.is_empty(),
        _ => false,
    }
}

fn pruned(sections: &[GenreSection]) -> Vec<GenreSection> {
    sections
        .iter()
        .filter_map(|section| {
            let items: Vec<GenreItem> = section
                .items
                .iter()
                .filter(|item| !blank(item))
                .cloned()
                .collect();

            (!items.is_empty()).then(|| GenreSection {
                title: section.title.clone(),
                items,
            })
        })
        .collect()
}

fn picks(library: &Entity<Library>, shelf: Shelf, seed: u64, cx: &App) -> Rc<Vec<Track>> {
    let tracks = library.read(cx).state(shelf).tracks();
    Rc::new(mixed_tracks(tracks, seed))
}

fn mixed_tracks(tracks: &[Track], seed: u64) -> Vec<Track> {
    let mut random = fastrand::Rng::with_seed(seed);
    let mut selected = tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.playable && track.id.is_some())
        .map(|(index, _)| index)
        .take(GROUP_SIZE)
        .collect::<Vec<_>>();
    let recent = selected.iter().copied().collect::<HashSet<_>>();
    let mut remaining = tracks
        .iter()
        .enumerate()
        .filter(|(index, track)| track.playable && track.id.is_some() && !recent.contains(index))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    random.shuffle(&mut remaining);

    let random_count = GROUP_SIZE.min(remaining.len());
    selected.extend(remaining.drain(..random_count));

    let mut artists = selected
        .iter()
        .map(|index| artist_key(&tracks[*index]))
        .collect::<HashSet<_>>();
    let mut fallback = Vec::new();
    let mut diverse_count = 0;
    for index in remaining {
        if diverse_count < GROUP_SIZE && artists.insert(artist_key(&tracks[index])) {
            selected.push(index);
            diverse_count += 1;
        } else {
            fallback.push(index);
        }
    }

    selected.extend(fallback.into_iter().take(LIMIT - selected.len()));
    let mut mixed = selected
        .into_iter()
        .map(|index| tracks[index].clone())
        .collect::<Vec<_>>();
    random.shuffle(&mut mixed);
    mixed
}

fn artist_key(track: &Track) -> &str {
    track
        .artist_refs
        .first()
        .map(|artist| artist.id.as_deref().unwrap_or(&artist.name))
        .unwrap_or(&track.artists)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::Duration;

    use music::{ArtistRef, Track};

    use super::{GROUP_SIZE, LIMIT, mixed_tracks};

    fn track(index: usize, artist: usize, playable: bool) -> Track {
        Track {
            id: Some(format!("track-{index}")),
            name: format!("Track {index}"),
            playable,
            artists: format!("Artist {artist}"),
            artist_refs: vec![ArtistRef {
                name: format!("Artist {artist}"),
                id: Some(format!("artist-{artist}")),
                channel: false,
            }],
            duration: Duration::from_secs(180),
            ..Default::default()
        }
    }

    #[test]
    fn mixed_selection_is_stable_and_has_no_duplicates() {
        let tracks = (0..60)
            .map(|index| track(index, index, true))
            .collect::<Vec<_>>();

        let first = mixed_tracks(&tracks, 42);
        let second = mixed_tracks(&tracks, 42);
        let ids = first
            .iter()
            .filter_map(|track| track.id.as_ref())
            .collect::<HashSet<_>>();

        assert_eq!(first, second);
        assert_eq!(first.len(), LIMIT);
        assert_eq!(ids.len(), LIMIT);
        for index in 0..GROUP_SIZE {
            let expected = format!("track-{index}");
            assert!(
                first
                    .iter()
                    .any(|track| track.id.as_deref() == Some(expected.as_str()))
            );
        }
    }

    #[test]
    fn mixed_selection_excludes_unavailable_tracks() {
        let tracks = (0..50)
            .map(|index| track(index, index, index % 2 == 0))
            .collect::<Vec<_>>();

        let selected = mixed_tracks(&tracks, 7);

        assert_eq!(selected.len(), 25);
        assert!(selected.iter().all(|track| track.playable));
    }

    #[test]
    fn mixed_selection_adds_artist_variety() {
        let tracks = (0..64)
            .map(|index| track(index, index.saturating_sub(23), true))
            .collect::<Vec<_>>();

        let selected = mixed_tracks(&tracks, 99);
        let artists = selected
            .iter()
            .map(|track| &track.artists)
            .collect::<HashSet<_>>();

        assert!(artists.len() > GROUP_SIZE);
    }
}
