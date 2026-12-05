//! Scrobbling
//!
//! One entity drives every service at once. [`Scrobbling`] holds a [`ScrobbleRow`] per service, follows
//! [`Playback`] and fans the same listen out to whichever rows are linked and turned on. The
//! provider the track came from hears about it too, so a server such as Navidrome keeps its own
//! play counts and now-playing list.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context as _, Result};
use gpui::{App, Context, Entity, SharedString, Task};
use music::scrobble::{self, Account, Link, Play, Secret, Service};
use music::{MusicApi, Report, Track};
use rusqlite::{OptionalExtension as _, params};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use storage::Database;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::playback::PlaybackEvent;
use crate::{AppSettings, Io, Playback, PlaybackState, Session, join};

/// What the settings row says when a link did not go through. The failure itself is in the log.
const FAILED: &str = "settings-scrobble-failed";
/// The `app_state` row that keeps the listens which did not go through.
const RETRY_KEY: &str = "scrobble_retry";
/// The most listens kept for one place. With the new listen a batch stays within Last.fm's 50.
const RETRY_CAP: usize = 49;

/// One state report on its way to the provider that served the track.
type Reported = (Arc<dyn MusicApi>, String, Report, Duration);
/// The listens a submission got through and the ones it did not.
type Settled = (Vec<Pending>, Vec<Pending>);

/// A listen that did not go through, kept until the next submission to the same place works.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Pending {
    /// The service id, or `provider:<slug>` for the provider that served the track.
    to: String,
    /// The track's id on its provider, which only a provider listen needs.
    track: String,
    artist: String,
    title: String,
    album: Option<String>,
    duration_ms: u64,
    /// When the listen began, in seconds since the Unix epoch.
    at: u64,
}

impl Pending {
    fn new(to: String, track: String, play: &Play) -> Self {
        Self {
            to,
            track,
            artist: play.artist.clone(),
            title: play.title.clone(),
            album: play.album.clone(),
            duration_ms: play.duration.as_millis() as u64,
            at: play
                .at
                .duration_since(UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
        }
    }

    fn play(&self) -> Play {
        Play {
            artist: self.artist.clone(),
            title: self.title.clone(),
            album: self.album.clone(),
            duration: Duration::from_millis(self.duration_ms),
            at: UNIX_EPOCH + Duration::from_secs(self.at),
        }
    }
}

/// One service's link as the settings screen sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ScrobbleState {
    Off,
    Linking,
    On(SharedString),
    Failed(&'static str),
}

/// A service, its link and the sender that link produced.
pub struct ScrobbleRow {
    service: Arc<dyn Service>,
    /// The stored account as settings last had it, blank when the service was never linked.
    account: Account,
    state: ScrobbleState,
    /// Whether the current play has already gone to this service. Per row, so one service being
    /// down never costs another its listen.
    sent: bool,
}

impl ScrobbleRow {
    pub fn id(&self) -> &'static str {
        self.service.id()
    }

    pub fn link(&self) -> Link {
        self.service.link()
    }

    pub fn signup(&self) -> Option<&'static str> {
        self.service.signup()
    }

    pub fn state(&self) -> &ScrobbleState {
        &self.state
    }

    pub fn linked(&self) -> bool {
        matches!(self.state, ScrobbleState::On(_))
    }

    pub fn linking(&self) -> bool {
        matches!(self.state, ScrobbleState::Linking)
    }

    /// Whether listens are being submitted. A linked service the user switched off stays linked.
    pub fn enabled(&self) -> bool {
        self.account.enabled
    }

    /// Whether listens go to this service right now.
    fn live(&self) -> bool {
        self.account.linked() && self.account.enabled
    }
}

pub struct Scrobbling {
    playback: Entity<Playback>,
    session: Entity<Session>,
    settings: Entity<AppSettings>,
    io: Io,
    rows: Vec<ScrobbleRow>,
    play: Option<Play>,
    current: Option<String>,
    started: SystemTime,
    /// Whether the current play has already gone to the provider it came from.
    reported: bool,
    /// Where the current track was last heard, for the report that says it stopped.
    position: Duration,
    /// The queue that sends state reports one at a time. A segue puts a stop and the next start
    /// back to back, and the start has to land last or the server forgets the new track.
    reports: mpsc::UnboundedSender<Reported>,
    link: Option<Task<()>>,
    waiting: Option<AbortHandle>,
    database: Database,
    /// The listens that did not go through, sent again with the next listen to the same place.
    retry: Vec<Pending>,
    /// Where submissions say what went through, so `retry` follows.
    settled: mpsc::UnboundedSender<Settled>,
    _settling: Task<()>,
}

impl Scrobbling {
    pub fn new(
        playback: Entity<Playback>,
        session: Entity<Session>,
        settings: Entity<AppSettings>,
        database: Database,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&playback, |this, _, event, cx| match event {
            PlaybackEvent::StartedPlayback => this.begin(cx),
            PlaybackEvent::EndedPlayback => this.end(cx),
            PlaybackEvent::Paused | PlaybackEvent::Seeked => this.moved(cx),
        })
        .detach();
        cx.observe(&playback, |this, _, cx| this.tick(cx)).detach();
        // a play is earned by the time listened, which moves on position reports
        let ticks = playback.read(cx).ticks().clone();
        cx.observe(&ticks, |this, _, cx| this.tick(cx)).detach();

        let rows = scrobble::services()
            .into_iter()
            .map(|service| ScrobbleRow {
                service,
                account: Account::default(),
                state: ScrobbleState::Off,
                sent: false,
            })
            .collect();

        let (settled, mut outcomes) = mpsc::unbounded_channel::<Settled>();
        let settling = cx.spawn(async move |this, cx| {
            while let Some((done, missed)) = outcomes.recv().await {
                if this
                    .update(cx, |this, _| this.settle(done, missed))
                    .is_err()
                {
                    break;
                }
            }
        });
        let retry = load_retry(&database).unwrap_or_else(|error| {
            log::warn!("scrobble: cannot read the listens to retry: {error:#}");
            Vec::new()
        });

        let mut scrobbling = Self {
            playback,
            session,
            settings,
            io: io.clone(),
            rows,
            play: None,
            current: None,
            started: SystemTime::now(),
            reported: false,
            position: Duration::ZERO,
            reports: send_reports(&io),
            link: None,
            waiting: None,
            database,
            retry,
            settled,
            _settling: settling,
        };
        scrobbling.rebuild(cx);
        scrobbling
    }

    pub fn rows(&self) -> &[ScrobbleRow] {
        &self.rows
    }

    /// Turns submissions to one service on or off. The link survives either way.
    pub fn set_enabled(&mut self, service: &str, enabled: bool, cx: &mut Context<Self>) {
        self.settings.update(cx, |settings, cx| {
            settings.set_scrobbling(service, enabled, cx)
        });
        self.rebuild(cx);
    }

    /// Runs one service's link. A `Link::Browser` or `Link::Keys` service opens the browser from
    /// inside the task, so the row sits in `Linking` until the user comes back or the wait ends.
    pub fn connect(&mut self, service: &str, secret: Secret, cx: &mut Context<Self>) {
        let Some(index) = self.rows.iter().position(|row| row.id() == service) else {
            return;
        };

        self.stop();
        let service = self.rows[index].service.clone();
        self.rows[index].state = ScrobbleState::Linking;
        cx.notify();

        let connecting = self.io.spawn(async move { service.connect(secret).await });
        self.waiting = Some(connecting.abort_handle());

        self.link = Some(cx.spawn(async move |this, cx| {
            let linked = join(connecting).await;

            this.update(cx, |this, cx| {
                this.link = None;
                this.waiting = None;
                match linked {
                    Ok(account) => {
                        let id = this.rows[index].id();
                        this.rows[index].state = ScrobbleState::Off;
                        this.settings
                            .update(cx, |settings, cx| settings.set_account(id, account, cx));
                        this.rebuild(cx);
                    }
                    Err(error) => {
                        log::warn!("scrobble: cannot link {}: {error:#}", this.rows[index].id());
                        this.rows[index].state = ScrobbleState::Failed(FAILED);
                    }
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// Forgets one service's account. A link still running is dropped first.
    pub fn disconnect(&mut self, service: &str, cx: &mut Context<Self>) {
        self.stop();
        self.settings.update(cx, |settings, cx| {
            settings.set_account(service, Account::default(), cx)
        });
        self.rebuild(cx);
    }

    /// Gives up on a link that is still waiting, so the user is not stuck watching a browser tab
    /// they already closed. The row falls back to whatever is stored for it.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        self.stop();
        for row in &mut self.rows {
            if row.linking() {
                row.state = ScrobbleState::Off;
            }
        }
        self.rebuild(cx);
    }

    /// Drops the running link and its task. The task owns the callback listener, so this frees
    /// the port too.
    fn stop(&mut self) {
        self.link = None;
        if let Some(waiting) = self.waiting.take() {
            waiting.abort();
        }
    }

    /// Rereads every stored account and rebuilds the senders. A row in the middle of a link keeps
    /// its state, so turning another service off cannot wipe the one the user is waiting on.
    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let accounts = self.settings.read(cx).scrobbling().clone();

        for row in &mut self.rows {
            row.account = accounts.get(row.id()).cloned().unwrap_or_default();
            if row.linking() {
                continue;
            }
            row.state = match row.account.linked() {
                true => ScrobbleState::On(SharedString::from(row.account.name.clone())),
                false => ScrobbleState::Off,
            };
        }
        cx.notify();
    }

    /// Starts a play and reports it to every live service. A pause and resume of the same track
    /// keeps the original start time, so the listen is timed from when it really began.
    fn begin(&mut self, cx: &mut Context<Self>) {
        let playback = self.playback.read(cx);
        let Some(track) = playback.track() else {
            return;
        };
        let resumed = track.id.is_some() && self.current == track.id;
        if !resumed {
            self.current = track.id.clone();
            self.started = SystemTime::now();
            self.reported = false;
            for row in &mut self.rows {
                row.sent = false;
            }
        }
        self.play = played(track, self.started);
        self.position = playback.position();
        self.report(Report::Playing, cx);
        let Some(play) = self.play.clone() else {
            return;
        };

        let muted = self.muted(cx);
        for row in &self.rows {
            if muted || !row.live() {
                continue;
            }
            let (service, account, play) = (row.service.clone(), row.account.clone(), play.clone());
            self.io.spawn(async move {
                if let Err(error) = service.now_playing(&account, &play).await {
                    log::warn!(
                        "scrobble: cannot report the current track to {}: {error:#}",
                        service.id()
                    );
                }
            });
        }
    }

    /// Reports a pause or a landed seek to the provider, for the track `begin` saw start. A
    /// track restored paused at launch was never reported, so it stays quiet until it plays.
    fn moved(&mut self, cx: &mut Context<Self>) {
        let playback = self.playback.read(cx);
        let id = playback.track().and_then(|track| track.id.as_ref());
        if self.current.is_none() || id != self.current.as_ref() {
            return;
        }
        let report = match playback.state() {
            PlaybackState::Playing => Report::Playing,
            _ => Report::Paused,
        };
        self.position = playback.position();
        self.report(report, cx);
    }

    /// Tells the provider the track stopped where it was last heard, since `Playback` has
    /// already reset its position by the time the end arrives.
    fn end(&mut self, cx: &mut Context<Self>) {
        self.report(Report::Stopped, cx);
        self.play = None;
        self.current = None;
        self.reported = false;
        for row in &mut self.rows {
            row.sent = false;
        }
    }

    /// Submits the play to every service that has not had it yet, once it has run long enough.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let Some(play) = self.play.as_ref() else {
            return;
        };
        let playback = self.playback.read(cx);
        if playback.track().and_then(|track| track.id.as_ref()) == self.current.as_ref() {
            self.position = playback.position();
        }
        if *playback.state() != PlaybackState::Playing || !play.earned(playback.position()) {
            return;
        }

        // `reported` and `sent` mean handed off: a listen that then fails goes to `retry`
        if !self.reported
            && let Some((client, id)) = self.provider(cx)
        {
            self.reported = true;
            let to = format!("provider:{}", self.provider_slug(&id, cx));
            let batch = self.batch(Pending::new(to, id, play));
            let settled = self.settled.clone();
            self.io.spawn(async move {
                let (mut done, mut missed) = (Vec::new(), Vec::new());
                for pending in batch {
                    match client.played(&pending.track, pending.play().at).await {
                        Ok(()) => done.push(pending),
                        Err(error) => {
                            log::warn!(
                                "scrobble: cannot submit the track to its provider: {error:#}"
                            );
                            missed.push(pending);
                        }
                    }
                }
                settled.send((done, missed)).ok();
            });
        }

        let muted = self.muted(cx);
        let mut submits = Vec::new();
        for row in &mut self.rows {
            if muted || row.sent || !row.live() {
                continue;
            }
            row.sent = true;
            submits.push((row.service.clone(), row.account.clone()));
        }
        let play = play.clone();
        for (service, account) in submits {
            let batch = self.batch(Pending::new(service.id().to_owned(), String::new(), &play));
            let settled = self.settled.clone();
            self.io.spawn(async move {
                let plays: Vec<Play> = batch.iter().map(Pending::play).collect();
                let outcome = match service.scrobble(&account, &plays).await {
                    Ok(()) => (batch, Vec::new()),
                    Err(error) => {
                        log::warn!(
                            "scrobble: cannot submit the track to {}: {error:#}",
                            service.id()
                        );
                        (Vec::new(), batch)
                    }
                };
                settled.send(outcome).ok();
            });
        }
    }

    /// The listens still owed to the place `pending` goes to, with `pending` last.
    fn batch(&self, pending: Pending) -> Vec<Pending> {
        let mut batch: Vec<Pending> = self
            .retry
            .iter()
            .filter(|kept| kept.to == pending.to)
            .cloned()
            .collect();
        batch.push(pending);
        batch
    }

    /// Takes a submission's outcome into `retry` and saves it when it changed.
    fn settle(&mut self, done: Vec<Pending>, missed: Vec<Pending>) {
        if !merge(&mut self.retry, &done, missed) {
            return;
        }
        if let Err(error) = save_retry(&self.database, &self.retry) {
            log::warn!("scrobble: cannot save the listens to retry: {error:#}");
        }
    }

    /// The provider a track id belongs to, as `provider` picks its client.
    fn provider_slug(&self, id: &str, cx: &App) -> &'static str {
        match music::is_local_id(id) {
            true => "local",
            false => self.session.read(cx).provider_slug().unwrap_or("unknown"),
        }
    }

    /// Whether the current track came from the active provider and the user asked to keep that
    /// provider's plays out of the linked services, usually because it scrobbles them on its own.
    /// Local files always go through, and the provider itself still hears the play.
    fn muted(&self, cx: &App) -> bool {
        let Some(id) = self.current.as_deref() else {
            return false;
        };
        let Some(provider) = self.session.read(cx).provider_slug() else {
            return false;
        };
        !music::is_local_id(id) && !self.settings.read(cx).scrobbles(provider)
    }

    /// Sends the provider the current track's state at the last position heard.
    fn report(&self, report: Report, cx: &App) {
        let Some((client, id)) = self.provider(cx) else {
            return;
        };
        self.reports.send((client, id, report, self.position)).ok();
    }

    /// The client that serves the current track, and the track's id on it. Local files go to
    /// the local client, which keeps no record and ignores the report.
    fn provider(&self, cx: &App) -> Option<(Arc<dyn MusicApi>, String)> {
        let id = self.current.clone()?;
        let session = self.session.read(cx);
        let client = match music::is_local_id(&id) {
            true => session.local_client(),
            false => session.client(),
        }?;
        Some((client, id))
    }
}

/// Turns a track into a listen. A track with no artist or no title is not submittable anywhere.
fn played(track: &Track, at: SystemTime) -> Option<Play> {
    let artist = track
        .artist_refs
        .first()
        .map(|artist| artist.name.clone())
        .unwrap_or_else(|| track.artists.clone());
    if artist.is_empty() || track.name.is_empty() {
        return None;
    }

    Some(Play {
        artist,
        title: track.name.clone(),
        album: Some(track.album.clone()).filter(|album| !album.is_empty()),
        duration: track.duration,
        at,
    })
}

/// Starts the task that sends state reports in the order they were queued. It ends when the
/// entity drops its sender.
fn send_reports(io: &Io) -> mpsc::UnboundedSender<Reported> {
    let (sender, mut queued) = mpsc::unbounded_channel::<Reported>();
    io.spawn(async move {
        while let Some((client, id, report, position)) = queued.recv().await {
            if let Err(error) = client.report(&id, report, position).await {
                log::warn!("scrobble: cannot report the track to its provider: {error:#}");
            }
        }
    });
    sender
}

/// Drops the listens that went through from `retry` and keeps the ones that did not, at most
/// `RETRY_CAP` per place with the newest kept. Says whether `retry` changed.
fn merge(retry: &mut Vec<Pending>, done: &[Pending], missed: Vec<Pending>) -> bool {
    let before = retry.len();
    retry.retain(|kept| !done.contains(kept));
    let mut changed = retry.len() != before;
    for pending in missed {
        if retry.contains(&pending) {
            continue;
        }
        let to = pending.to.clone();
        retry.push(pending);
        changed = true;
        let kept = retry.iter().filter(|kept| kept.to == to).count();
        if kept > RETRY_CAP
            && let Some(oldest) = retry.iter().position(|kept| kept.to == to)
        {
            retry.remove(oldest);
        }
    }
    changed
}

fn load_retry(database: &Database) -> Result<Vec<Pending>> {
    let encoded: Option<String> = database
        .open()?
        .query_row(
            "SELECT value FROM app_state WHERE key = ?",
            params![RETRY_KEY],
            |row| row.get(0),
        )
        .optional()
        .context("cannot read the listens to retry")?;
    encoded.map_or(Ok(Vec::new()), |encoded| {
        serde_json::from_str(&encoded).context("cannot decode the listens to retry")
    })
}

/// Saves `retry` on the calling thread. It is small and only changes when a listen fails or a
/// failed one finally goes through.
fn save_retry(database: &Database, retry: &[Pending]) -> Result<()> {
    let encoded = serde_json::to_string(retry).context("cannot encode the listens to retry")?;
    database
        .open()?
        .execute(
            "INSERT INTO app_state (key, value) VALUES (?, ?)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![RETRY_KEY, encoded],
        )
        .context("cannot save the listens to retry")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(to: &str, at: u64) -> Pending {
        Pending {
            to: to.to_owned(),
            track: String::new(),
            artist: "artist".to_owned(),
            title: "title".to_owned(),
            album: None,
            duration_ms: 200_000,
            at,
        }
    }

    #[test]
    fn a_failed_listen_waits_until_one_goes_through() {
        let mut retry = Vec::new();
        assert!(merge(&mut retry, &[], vec![pending("lastfm", 1)]));
        assert!(!merge(&mut retry, &[], vec![pending("lastfm", 1)]));
        assert_eq!(retry, vec![pending("lastfm", 1)]);

        let sent = [pending("lastfm", 1), pending("lastfm", 2)];
        assert!(merge(&mut retry, &sent, Vec::new()));
        assert!(retry.is_empty());
    }

    #[test]
    fn the_queue_keeps_the_newest_listens_per_place() {
        let mut retry = vec![pending("listenbrainz", 0)];
        let missed = (1..=RETRY_CAP as u64 + 5)
            .map(|at| pending("lastfm", at))
            .collect();
        merge(&mut retry, &[], missed);
        let lastfm: Vec<u64> = retry
            .iter()
            .filter(|kept| kept.to == "lastfm")
            .map(|kept| kept.at)
            .collect();
        assert_eq!(lastfm.len(), RETRY_CAP);
        assert_eq!(lastfm[0], 6);
        assert!(retry.contains(&pending("listenbrainz", 0)));
    }

    #[test]
    fn a_kept_listen_reads_back_as_the_same_play() {
        let play = pending("lastfm", 1_700_000_000).play();
        assert_eq!(
            Pending::new("lastfm".to_owned(), String::new(), &play),
            pending("lastfm", 1_700_000_000)
        );
    }
}
