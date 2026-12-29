mod artist;
mod catalog;
mod control;
mod cover;
mod detail;
mod discord;
mod downloads;
pub mod drives;
mod equalizer;
mod explore;
mod genre;
mod guest_likes;
mod history;
mod home;
mod library;
mod links;
mod listening;
mod logging;
mod lyrics;
mod mosaic;
mod network;
mod outputs;
mod overload;
mod pins;
mod playback;
mod potoken;
mod profile;
mod queue;
mod remote;
mod requirements;
mod scan;
mod scrobble;
mod search;
mod session;
mod settings;
mod sheets;
mod signal;
mod snapshot;
mod song;
mod sponsorblock;
mod tags;
mod toast;
mod updates;
mod usage;
mod vault;
mod video;
mod wake;
mod window_shape;

pub use artist::{ArtistDetail, ArtistDetailEvent};
pub use control::Control;
pub use cover::Cover;
pub use detail::{Collection, Detail, DetailEvent, Header, Reorder};
pub use downloads::{
    Active, Downloads, DownloadsChanged, Pending, Progress, Remaining, Subject, downloaded,
};
pub use equalizer::{DeviceRule, Equalizer, RuleDevice, Sound};
pub use explore::{Explore, Related, Sending, Uploads};
pub use genre::{GenreDetails, Genres};
pub use history::{History, HistoryState};
pub use home::{Home, HomeFilter};
pub use library::{
    Addition, CoverEdit, Kept, Leaving, Library, LibraryEvent, LibraryPart, LibraryState,
    MergePlan, Problem, Ready, Shelf, cover_problem, holds_once,
};
pub use links::{Links, Opened};
pub use listening::{
    CODE_LENGTH as SESSION_CODE_LENGTH, Listening, Member as RoomMember, Room, sessions_enabled,
};
pub use logging::log_file;
pub use lyrics::{Lyrics, LyricsState};
pub use music::Repeat;
pub use network::{Network, Reconnected, metered};
pub use outputs::Outputs;
pub use overload::OutputLevel;
pub use pins::{PinSort, Pins};
pub use playback::{
    Origin, Playback, PlaybackState, PositionTick, Sleep, Unreachable, VOLUME_STEP, Whence,
};
pub use profile::Profile;
pub use queue::{
    Queue, QueueKind, QueuePlacement, QueuePosition, QueueSections, QueueSlot, QueueView, Resume,
    Stub,
};
pub use remote::{Remote, attach as attach_remote};
pub use requirements::{Requirement, Requirements};
pub use scan::Scan;
pub use scrobble::{ScrobbleRow, ScrobbleState, Scrobbling};
pub use search::{AlbumHit, ArtistHit, Hit, Kind, PlaylistHit, Scope, Search};
pub use session::{
    Failure, LocalFolder, ProviderInfo, Session, SessionEvent, SessionState, folder_tree,
};
pub use settings::{
    AppSettings, DiscordName, FilterValue, ImmersiveControlsAutohide, LYRICS_SOURCES, PageWidth,
    PlayerBarLayout, PlayerStyle, Reloaded, RomanizationScripts, SYSTEM_FONT, SideTab, ThemeFamily,
    ThemeOffer, ThemeVariant, YouTubeBarLayout, equalizer_profile_label, remember_window,
    window_placement,
};
pub use signal::{Change, Equalizing, FLOAT_BITS, Following, Signal, SignalPath};
pub use song::SongDetail;
pub use sponsorblock::SponsorBlock;
pub use tags::{TagState, Tags};
pub use toast::{Outcome, Target, Toast, ToastAction, Toasts};
pub use updates::{
    Channel, Release, UpdateState, Updates, commit, start_staged, updates_itself, version,
};
pub use usage::Usage;
pub use vault::CACHE_GB_RANGE;
pub use video::{Availability, Video, VideoHeight, VideoMode, VideoSettings};
pub use wake::Wake;
pub use window_shape::{apply_window_rounding, install_rounded_window_hook};

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use music::{LyricsProvider, MusicProvider};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

#[derive(Clone)]
pub struct Io(Arc<Runtime>);

impl Global for Io {}

/// Worker threads for the tokio runtime. The work here is network calls and the json they
/// answer with, never a long computation, so the default of one worker per core buys nothing
/// and costs a stack and an allocator arena each.
const WORKERS: usize = 4;
/// The ceiling on blocking threads, which is where the sqlite reads, the artwork disk cache and
/// DNS lookups go. The artwork cache sits behind one lock, so threads past a handful only queue
/// on it while each holds a stack and an allocator arena. The default is 512.
const BLOCKING: usize = 8;
/// How long an idle blocking thread lingers before it exits. A burst of cover reads should not
/// leave its threads parked for the default ten seconds.
const LINGER: Duration = Duration::from_secs(2);

impl Io {
    pub fn new() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKERS)
            .max_blocking_threads(BLOCKING)
            .thread_keep_alive(LINGER)
            .thread_name("maple-io")
            .enable_all()
            .build()?;

        Ok(Self(Arc::new(runtime)))
    }

    pub fn global(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.0.handle().clone()
    }

    pub fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(future)
    }

    /// Loads on tokio and applies the result on the entity's thread. The caller retains the task.
    pub fn load<E: 'static, T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T>> + Send + 'static,
        apply: impl FnOnce(&mut E, Result<T>, &mut Context<E>) + 'static,
        cx: &mut Context<E>,
    ) -> Task<()> {
        let io = self.clone();
        cx.spawn(async move |this, cx| {
            let loaded = join(io.spawn(work)).await;
            this.update(cx, |this, cx| apply(this, loaded, cx)).ok();
        })
    }

    pub fn spawn_blocking<F, R>(&self, func: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.0.spawn_blocking(func)
    }
}

pub(crate) async fn join<T>(handle: JoinHandle<Result<T>>) -> Result<T> {
    handle.await?
}

/// Hands the free pages of the malloc heap back to the kernel after a burst of short-lived
/// allocations. The app runs on one malloc arena, which otherwise keeps what a burst freed resident.
/// It locks the heap while it walks it, so call it off the main thread and only once a burst is over.
pub(crate) fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// Flattens a failed call's reason and tells `Network` about it, so one screen's failure puts
/// the whole app offline rather than only its own page.
pub(crate) fn blamed(error: &anyhow::Error, cx: &mut gpui::App) -> String {
    let reason = format!("{error:#}");
    Network::failed(&reason, cx);
    reason
}

/// Tells `Network` about a failure a caller only logs. An outage is then noticed at the first
/// call that runs into it, rather than the first one that happens to put its reason on a page.
pub(crate) fn noted(error: &anyhow::Error, cx: &mut gpui::App) {
    Network::failed(&format!("{error:#}"), cx);
}

/// Reports a network call's outcome to `Network` and turns its failure into the reason a screen
/// stores. A success is what puts the app back online the moment one load gets through.
pub(crate) fn settled<T>(result: Result<T>, cx: &mut gpui::App) -> std::result::Result<T, String> {
    match result {
        Ok(value) => {
            Network::reached(cx);
            Ok(value)
        }
        Err(error) => Err(blamed(&error, cx)),
    }
}

pub struct Maple {
    pub session: Entity<Session>,
    pub control: Entity<Control>,
    pub cover: Entity<Cover>,
    pub downloads: Entity<Downloads>,
    pub equalizer: Entity<Equalizer>,
    pub library: Entity<Library>,
    pub links: Entity<Links>,
    pub listening: Entity<Listening>,
    pub history: Entity<History>,
    pub lyrics: Entity<Lyrics>,
    pub network: Entity<Network>,
    pub outputs: Entity<Outputs>,
    pub pins: Entity<Pins>,
    pub playback: Entity<Playback>,
    pub sponsorblock: Entity<SponsorBlock>,
    /// The window that mints YouTube's proof-of-origin token. Nothing reads it; it is held so
    /// that it keeps ticking.
    pub potoken: Entity<potoken::PoToken>,
    pub queue: Entity<Queue>,
    pub requirements: Entity<Requirements>,
    pub scan: Entity<Scan>,
    pub scrobbling: Entity<Scrobbling>,
    pub settings: Entity<AppSettings>,
    pub signal: Entity<Signal>,
    pub updates: Entity<Updates>,
    pub uploads: Entity<Uploads>,
    pub usage: Entity<Usage>,
    pub video: Entity<Video>,
    pub wake: Entity<Wake>,
}

impl Global for Maple {}

impl Maple {
    pub fn global(cx: &App) -> &Self {
        cx.global()
    }
}

pub fn init(
    cx: &mut App,
    io: Io,
    database: storage::Database,
    providers: Vec<Arc<dyn MusicProvider>>,
    local_provider: Arc<dyn MusicProvider>,
    lyrics_providers: Vec<Arc<dyn LyricsProvider>>,
) {
    cx.set_global(io.clone());
    let settings = cx.new(|cx| {
        let mut settings = AppSettings::load(database.clone());
        settings.watch_files(cx);
        settings.save_on_quit(cx);
        settings.report_broken(cx);
        settings
    });
    // The vault learns its caching setting here, before Playback exists, so it is set from the
    // first load.
    music::vault::Vault::set_keeping(
        settings.read(cx).keep_tracks(),
        vault::bytes(settings.read(cx).cache_gb()),
    );
    let session =
        cx.new(|cx| Session::new(providers, local_provider, settings.clone(), io.clone(), cx));
    let network = cx.new(|cx| Network::new(session.clone(), settings.clone(), io.clone(), cx));
    // A run that started without a network never signed out, so the account it kept is tried
    // again the moment there is one.
    session.update(cx, |_, cx| {
        cx.subscribe(&network, |this, _, _: &Reconnected, cx| {
            this.restore_if_offline(cx)
        })
        .detach();
    });
    // A toast can carry an Undo that acts on the account it was shown for, so no such toast
    // outlives it. A plain one stays, since the sign-out can be what it explains.
    cx.subscribe(&session, |_, event, cx| {
        if let SessionEvent::SignedOut = event {
            Toasts::clear_account(cx);
        }
    })
    .detach();
    let cache = storage::Cache::standard();
    let library =
        cx.new(|cx| Library::new(session.clone(), io.clone(), cache, database.clone(), cx));
    let queue = cx.new(|cx| Queue::new(session.clone(), settings.clone(), cx));
    // Playback starts no engine until a provider is up, so the saved device is handed over
    // before any stream opens.
    let equalizer = cx.new(|cx| Equalizer::new(settings.clone(), cx));
    let playback = cx.new(|cx| {
        Playback::new(
            session.clone(),
            queue.clone(),
            settings.clone(),
            &equalizer,
            &library,
            cx,
        )
    });
    let outputs = cx.new(|cx| Outputs::new(settings.clone(), playback.clone(), cx));
    let sponsorblock = cx.new(|cx| {
        sponsorblock::SponsorBlock::new(
            playback.clone(),
            session.clone(),
            settings.clone(),
            &network,
            cx,
        )
    });
    let video = cx.new(|cx| Video::new(playback.clone(), session.clone(), settings.clone(), cx));
    let downloads = cx.new(|cx| {
        Downloads::new(
            session.clone(),
            playback.clone(),
            &network,
            database.clone(),
            io.clone(),
            cx,
        )
    });
    // The pins and the open page follow a playlist to its new id by themselves.
    cx.subscribe(&library, {
        let (playback, downloads) = (playback.clone(), downloads.clone());
        move |library, event, cx| {
            let LibraryEvent::PlaylistMoved { from, to } = event else {
                return;
            };
            let mut origin = Origin::playlist(to.clone());
            if let Some(playlist) = library.read(cx).playlist(to) {
                origin = origin.named(playlist.name.clone());
            }
            playback.update(cx, |playback, cx| {
                playback.rename_origin(&Origin::playlist(from.clone()), &origin, cx)
            });
            downloads.update(cx, |downloads, cx| downloads.rename_playlist(from, to, cx));
        }
    })
    .detach();
    let uploads =
        cx.new(|cx| Uploads::new(session.clone(), library.clone(), &network, io.clone(), cx));
    equalizer.update(cx, |equalizer, cx| {
        equalizer.follow(&playback, &outputs, cx)
    });
    let history = cx.new(|cx| {
        History::new(
            session.clone(),
            playback.clone(),
            database.clone(),
            io.clone(),
            cx,
        )
    });
    let scan = cx.new(|cx| Scan::new(session.clone(), cx));
    let scrobbling = cx.new(|cx| {
        Scrobbling::new(
            playback.clone(),
            session.clone(),
            settings.clone(),
            database.clone(),
            io.clone(),
            cx,
        )
    });
    let lyrics = cx.new(|cx| {
        Lyrics::new(
            playback.clone(),
            queue.clone(),
            session.clone(),
            settings.clone(),
            lyrics_providers,
            io.clone(),
            cx,
        )
    });
    let cover = cx.new(|cx| Cover::new(session.clone(), playback.clone(), io.clone(), cx));
    let updates = cx.new(|cx| Updates::new(settings.clone(), io.clone(), cx));
    let requirements = cx.new(|cx| {
        Requirements::new(
            settings.clone(),
            session.clone(),
            outputs.clone(),
            io.clone(),
            cx,
        )
    });
    let usage = cx.new(|cx| Usage::new(session.clone(), database, io.clone(), cx));
    let pins = cx.new(|cx| Pins::new(settings.clone(), library.clone(), session.clone(), cx));
    let potoken = potoken::attach(cx);
    let signal = cx.new(|cx| Signal::new(playback.clone(), outputs.clone(), equalizer.clone(), cx));
    let wake = cx.new(|cx| Wake::new(settings.clone(), playback.clone(), io.clone(), cx));
    let listening = cx.new(|cx| {
        Listening::new(
            playback.clone(),
            queue.clone(),
            session.clone(),
            settings.clone(),
            io.clone(),
            cx,
        )
    });
    let links = cx.new(|cx| Links::new(session.clone(), settings.clone(), cx));
    let control = cx.new(|cx| Control::new(session.clone(), playback.clone(), library.clone(), cx));
    discord::attach(
        playback.clone(),
        settings.clone(),
        session.clone(),
        cover.clone(),
        io,
        cx,
    );

    cx.set_global(Maple {
        sponsorblock,
        session,
        control,
        cover,
        downloads,
        equalizer,
        library,
        links,
        listening,
        history,
        lyrics,
        network,
        outputs,
        pins,
        playback,
        potoken,
        queue,
        requirements,
        scan,
        scrobbling,
        settings,
        signal,
        updates,
        uploads,
        usage,
        video,
        wake,
    });
}
