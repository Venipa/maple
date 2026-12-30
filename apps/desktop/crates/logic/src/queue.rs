//! The play order around the current song: what was played, what plays now and what comes next.
//!
//! [`Order`] is the whole model. It knows where a hand-queued song goes, how shuffle mixes and
//! restores a collection, what a selection does to the songs it skips, and what is saved for the
//! next launch. It holds no UI state, so the desktop app wraps it in an entity and a phone can
//! drive it from another player.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use music::{ArtistRef, Track};
use serde::{Deserialize, Serialize};

use crate::station::unheard;

mod sections;
pub use sections::{QueuePosition, QueueSections, QueueSlot};

const PAST_LIMIT: usize = 500;
const KEPT_PAST: usize = 20;
const KEPT_UPCOMING: usize = 200;

/// A queue as it is saved for the next launch. `O` is how the app names the collection a track
/// was queued from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    default,
    bound(serialize = "O: Serialize", deserialize = "O: Deserialize<'de>")
)]
pub struct Resume<O> {
    pub provider: String,
    pub position: f32,
    /// The collections the saved tracks were queued from. Each stub points into this list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub origins: Vec<O>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<Stub>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub past: Vec<Stub>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub upcoming: Vec<Stub>,
}

/// A track as a saved queue keeps it: what the queue and the player bar show of it, which is
/// enough to list it and to ask the provider for it again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stub {
    pub id: String,
    pub name: String,
    pub artists: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub credited: Vec<ArtistRef>,
    pub album: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub album_artist: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub album_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<String>,
    pub seconds: f32,
    pub explicit: bool,
    /// Which of the resume's `origins` the track was queued from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<usize>,
    /// Provenance survives saving and replaying history.
    #[serde(skip_serializing_if = "QueueKind::is_context")]
    pub kind: QueueKind,
}

impl<O> Default for Resume<O> {
    fn default() -> Self {
        Self {
            provider: String::new(),
            position: 0.,
            origins: Vec::new(),
            current: None,
            past: Vec::new(),
            upcoming: Vec::new(),
        }
    }
}

/// One occurrence with identity, collection and provenance independent of position.
/// Source and active orders share its immutable song metadata.
#[derive(Clone, Debug, PartialEq)]
struct Entry<O> {
    uid: String,
    track: Arc<Track>,
    origin: Option<O>,
    kind: QueueKind,
}

/// Where fetched tracks go in the queue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueuePlacement {
    /// Right after the current track.
    Next,
    /// After the tracks queued by hand, ahead of the rest of the source.
    End,
    /// After everything, once the source has run out.
    Last,
    /// After this many upcoming tracks; a gap past the end appends.
    Gap(usize),
}

impl QueuePlacement {
    /// The toast key for a placement worth announcing.
    pub fn toast(self, source: &str) -> Option<String> {
        match self {
            Self::Next => Some(format!("toast-next-{source}")),
            Self::End => Some(format!("toast-queued-{source}")),
            Self::Last => Some(format!("toast-last-{source}")),
            Self::Gap(_) => None,
        }
    }
}

/// Why a song is in play order, independent of where it currently sits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QueueKind {
    #[default]
    Context,
    Queued,
    Suggested,
}

impl QueueKind {
    fn is_context(&self) -> bool {
        *self == Self::Context
    }

    pub fn heading(self) -> &'static str {
        match self {
            Self::Context => "queue-up-next",
            Self::Queued => "queue-next-in-queue",
            Self::Suggested => "queue-similar",
        }
    }
}

impl<O: PartialEq> Entry<O> {
    /// Whether the collection `origin` brought the song, rather than the listener or Autoplay.
    fn lined_up_by(&self, origin: &O) -> bool {
        self.kind.is_context() && self.origin.as_ref() == Some(origin)
    }
}

impl<O> Entry<O> {
    fn new(track: Track, origin: Option<O>, kind: QueueKind) -> Self {
        Self::with_uid(queue_uid(), track, origin, kind)
    }

    fn with_uid(uid: String, track: Track, origin: Option<O>, kind: QueueKind) -> Self {
        Self {
            uid,
            track: Arc::new(track),
            origin,
            kind,
        }
    }
}

/// A track removed from the queue on its own, and where it sat. Handing it back to
/// [`Order::put_back`] undoes the removal.
pub struct Removed<O> {
    entry: Entry<O>,
    index: usize,
    batch: u64,
}

impl<O> Removed<O> {
    /// The name of the removed track.
    pub fn name(&self) -> &str {
        &self.entry.track.name
    }

    /// The artwork of the removed track, when it has any.
    pub fn cover(&self) -> Option<&str> {
        self.entry.track.cover.as_deref()
    }
}

fn stub(track: &Track) -> Option<Stub> {
    Some(Stub {
        id: track.id.clone()?,
        name: track.name.clone(),
        artists: track.artists.clone(),
        credited: track.artist_refs.clone(),
        album: track.album.clone(),
        album_artist: track.album_artist.clone(),
        album_id: track.album_id.clone(),
        cover: track.cover.clone(),
        seconds: track.duration.as_secs_f32(),
        explicit: track.explicit,
        from: None,
        kind: QueueKind::Context,
    })
}

fn hydrate(stub: Stub) -> Track {
    Track {
        id: Some(stub.id),
        name: stub.name,
        playable: true,
        artists: stub.artists,
        artist_refs: stub.credited,
        album: stub.album,
        album_artist: stub.album_artist,
        album_id: stub.album_id,
        cover: stub.cover,
        duration: Duration::from_secs_f32(stub.seconds.max(0.)),
        explicit: stub.explicit,
        ..Default::default()
    }
}

/// Snapshots provenance and collection metadata for the next launch, omitting suggestions.
fn record<'a, O: Clone + PartialEq + 'a>(
    provider: &str,
    past: &[Entry<O>],
    current: Option<&Entry<O>>,
    upcoming: impl Iterator<Item = &'a Entry<O>>,
) -> Resume<O> {
    let mut origins: Vec<O> = Vec::new();
    let mut save = |entry: &Entry<O>| {
        let mut stub = stub(&entry.track)?;
        stub.kind = entry.kind;
        stub.from = entry.origin.as_ref().map(|origin| {
            match origins.iter().position(|known| known == origin) {
                Some(index) => index,
                None => {
                    origins.push(origin.clone());
                    origins.len() - 1
                }
            }
        });
        Some(stub)
    };
    let past = past[past.len().saturating_sub(KEPT_PAST)..]
        .iter()
        .filter_map(&mut save)
        .collect();
    let current = current.and_then(&mut save);
    let upcoming = upcoming
        .filter(|entry| entry.kind != QueueKind::Suggested)
        .take(KEPT_UPCOMING)
        .filter_map(save)
        .collect();
    Resume {
        provider: provider.to_owned(),
        position: 0.,
        origins,
        current,
        past,
        upcoming,
    }
}

fn local(track: &Track) -> bool {
    track.id.as_deref().is_some_and(music::is_local_id)
}

fn sift<T>(
    past: &mut Vec<T>,
    current: &mut Option<T>,
    upcoming: &mut VecDeque<T>,
    source: &mut Vec<T>,
    keep: impl Fn(&T) -> bool,
) -> bool {
    let tally = |past: &Vec<T>, current: &Option<T>, upcoming: &VecDeque<T>, source: &Vec<T>| {
        past.len() + usize::from(current.is_some()) + upcoming.len() + source.len()
    };

    let before = tally(past, current, upcoming, source);
    past.retain(&keep);
    if current.as_ref().is_some_and(|item| !keep(item)) {
        *current = None;
    }
    upcoming.retain(&keep);
    source.retain(&keep);
    before != tally(past, current, upcoming, source)
}

fn scramble<O: Clone>(
    upcoming: &mut VecDeque<Entry<O>>,
    source: &[Entry<O>],
    current: Option<&Entry<O>>,
) {
    let mut entries = unknown(upcoming, source);
    entries.extend(
        source
            .iter()
            .filter(|entry| current.is_none_or(|playing| entry.uid != playing.uid))
            .cloned(),
    );

    fastrand::shuffle(&mut entries);
    *upcoming = entries.into();
}

fn restore<O: Clone>(
    upcoming: &mut VecDeque<Entry<O>>,
    source: &[Entry<O>],
    current: Option<&Entry<O>>,
) {
    let extra = unknown(upcoming, source);
    let at = current.and_then(|playing| source.iter().position(|entry| entry.uid == playing.uid));
    let tail = match at {
        Some(at) => &source[at + 1..],
        None => source,
    };

    *upcoming = tail.iter().cloned().chain(extra).collect();
}

fn move_item<T>(items: &mut VecDeque<T>, from: usize, to: usize) -> bool {
    if from >= items.len() || to >= items.len() || from == to {
        return false;
    }
    let Some(item) = items.remove(from) else {
        return false;
    };
    items.insert(to, item);
    true
}

fn select_past<T>(
    past: &mut Vec<T>,
    current: &mut Option<T>,
    upcoming: &mut VecDeque<T>,
    index: usize,
) -> bool {
    if index >= past.len() {
        return false;
    }

    let mut replay = VecDeque::from(past.split_off(index));
    let selected = replay.pop_front().expect("past index was checked");
    if let Some(playing) = current.replace(selected) {
        replay.push_back(playing);
    }
    replay.append(upcoming);
    *upcoming = replay;
    true
}

fn select_upcoming<T>(
    past: &mut Vec<T>,
    current: &mut Option<T>,
    upcoming: &mut VecDeque<T>,
    index: usize,
    preserve: impl Fn(&T) -> bool,
) -> bool {
    let Some(selected) = upcoming.remove(index) else {
        return false;
    };

    past.extend(current.replace(selected));
    // Songs jumped over were never heard, so they leave the queue instead of joining the past.
    let mut kept: VecDeque<T> = upcoming.drain(..index).filter(preserve).collect();
    kept.append(upcoming);
    *upcoming = kept;
    true
}

/// Puts back the collection songs `entries` lacks, each after the song that precedes it in
/// `source`, so a repeat loop plays the songs a jump ahead left out of the queue.
fn readmit<O: Clone>(entries: Vec<Entry<O>>, source: &[Entry<O>]) -> Vec<Entry<O>> {
    let at: HashMap<&str, usize> = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| (entry.uid.as_str(), index))
        .collect();
    let mut after = 0;
    let mut missing = Vec::new();
    for entry in source {
        match at.get(entry.uid.as_str()) {
            Some(&index) => after = index + 1,
            None => missing.push((after, entry.clone())),
        }
    }
    if missing.is_empty() {
        return entries;
    }
    missing.sort_by_key(|(after, _)| *after);
    let mut missing = missing.into_iter().peekable();
    let mut merged = Vec::with_capacity(entries.len() + missing.len());
    for (index, entry) in entries.into_iter().enumerate() {
        while let Some((_, gap)) = missing.next_if(|(after, _)| *after == index) {
            merged.push(gap);
        }
        merged.push(entry);
    }
    merged.extend(missing.map(|(_, entry)| entry));
    merged
}

fn trim<T>(past: &mut Vec<T>, limit: usize) {
    past.drain(..past.len().saturating_sub(limit));
}

fn in_order<'a, T: PartialEq + 'a>(sequence: impl Iterator<Item = &'a T>, source: &[T]) -> bool {
    sequence.eq(source.iter())
}

/// The index a song at `from` ends up at when it is dropped into `gap` of a list of `len`, the gap
/// `n` being the one in front of the song at `n`. Taking the song out first moves every gap
/// behind it down by one.
pub fn gap_target(from: usize, gap: usize, len: usize) -> usize {
    let gap = gap.min(len);
    if gap > from { gap - 1 } else { gap }
}

/// Pairs each track with the collection it was queued from.
fn tagged<O: Clone>(
    tracks: impl IntoIterator<Item = Track>,
    origin: Option<O>,
    kind: QueueKind,
) -> impl Iterator<Item = Entry<O>> {
    tracks
        .into_iter()
        .map(move |track| Entry::new(track, origin.clone(), kind))
}

/// The collection order a play order keeps for reset and unshuffle.
fn source_of<O>(entries: impl IntoIterator<Item = Entry<O>>) -> Vec<Entry<O>> {
    entries
        .into_iter()
        .filter(|entry| entry.kind == QueueKind::Context)
        .collect()
}

/// The entries `upcoming` holds that are not occurrences from `source`, such as a song added by
/// hand that the collection also has.
fn unknown<O>(upcoming: &mut VecDeque<Entry<O>>, source: &[Entry<O>]) -> Vec<Entry<O>> {
    let known: HashSet<&str> = source.iter().map(|entry| entry.uid.as_str()).collect();
    upcoming
        .drain(..)
        .filter(|entry| !known.contains(entry.uid.as_str()))
        .collect()
}

/// One play order around the current song. Entries retain their provenance when moved;
/// `source` keeps only the original collection order for reset and unshuffle. Every edit that
/// changes the order moves [`Order::revision`] on, which is how an owner learns to redraw and
/// save.
pub struct Order<O> {
    past: Vec<Entry<O>>,
    current: Option<Entry<O>>,
    upcoming: VecDeque<Entry<O>>,
    source: Vec<Entry<O>>,
    /// Derived runs are rebuilt on edits, so playback-clock redraws never scan the playlist.
    pub sections: QueueSections,
    shuffle: bool,
    revision: u64,
    /// Counts the times the suggestions were replaced or dropped.
    suggested: u64,
}

impl<O: Clone + PartialEq> Order<O> {
    /// An empty order that shuffles what it is given when `shuffle` is on.
    pub fn new(shuffle: bool) -> Self {
        Self {
            past: Vec::new(),
            current: None,
            upcoming: VecDeque::new(),
            source: Vec::new(),
            sections: QueueSections::new(0, false, []),
            shuffle,
            revision: 0,
            suggested: 0,
        }
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        self.reorder();
        self.changed();
    }

    /// Rebuilds collection order while keeping additions and recommendations out of the source.
    /// Shuffling mixes the hand-queued songs in with the collection, so turning shuffle off and
    /// on again reshuffles the whole queue. Unshuffling queues every song the collection lacks
    /// by hand again, ahead of the collection.
    fn reorder(&mut self) {
        let shuffle = self.shuffle;
        let known: HashSet<&str> = self.source.iter().map(|entry| entry.uid.as_str()).collect();
        let mut suggested = VecDeque::new();
        let mut manual = VecDeque::new();
        self.upcoming.retain(|entry| match entry.kind {
            QueueKind::Context if shuffle || known.contains(entry.uid.as_str()) => true,
            QueueKind::Queued if shuffle => true,
            QueueKind::Context | QueueKind::Queued => {
                manual.push_back(Entry {
                    kind: QueueKind::Queued,
                    ..entry.clone()
                });
                false
            }
            QueueKind::Suggested => {
                suggested.push_back(entry.clone());
                false
            }
        });
        match shuffle {
            true => {
                scramble(&mut self.upcoming, &self.source, self.current.as_ref());
                for entry in &mut self.upcoming {
                    entry.kind = QueueKind::Context;
                }
            }
            false => restore(&mut self.upcoming, &self.source, self.current.as_ref()),
        }
        manual.append(&mut self.upcoming);
        self.upcoming = manual;
        self.upcoming.append(&mut suggested);
    }

    fn changed(&mut self) {
        trim(&mut self.past, PAST_LIMIT);
        self.sections = QueueSections::new(
            self.past.len(),
            self.current.is_some(),
            self.upcoming.iter().map(|entry| entry.kind),
        );
        self.revision = self.revision.wrapping_add(1);
    }

    fn blank(&self) -> bool {
        self.past.is_empty() && self.current.is_none() && self.upcoming.is_empty()
    }

    /// What to save of this order for the next launch of `provider`, or nothing when it is empty.
    pub fn record(&self, provider: &str) -> Option<Resume<O>> {
        (!self.blank()).then(|| {
            record(
                provider,
                &self.past,
                self.current.as_ref(),
                self.upcoming.iter(),
            )
        })
    }

    /// Restores a saved queue.
    pub fn revive(&mut self, resume: Resume<O>) -> Option<Track> {
        let origins = resume.origins;
        let entry = |stub: Stub| {
            let kind = stub.kind;
            let origin = stub.from.and_then(|index| origins.get(index).cloned());
            Entry::new(hydrate(stub), origin, kind)
        };
        self.past = resume.past.into_iter().map(entry).collect();
        self.current = resume.current.map(entry);
        self.upcoming = resume.upcoming.into_iter().map(entry).collect();
        self.suggested += 1;
        self.source = source_of(
            self.past
                .iter()
                .chain(self.current.as_ref())
                .chain(self.upcoming.iter())
                .cloned(),
        );
        self.changed();
        self.current().cloned()
    }

    /// Drops the recommendations, saying whether there were any.
    fn drop_suggested(&mut self) -> bool {
        let before = self.upcoming.len();
        self.upcoming
            .retain(|entry| entry.kind != QueueKind::Suggested);
        before != self.upcoming.len()
    }

    /// Drops everything but the listener's own files, as when the account signs out.
    pub fn purge(&mut self) {
        let suggested = self.drop_suggested();
        self.suggested += 1;
        let sifted = sift(
            &mut self.past,
            &mut self.current,
            &mut self.upcoming,
            &mut self.source,
            |entry| local(&entry.track),
        );
        if suggested || sifted {
            self.changed();
        }
    }

    /// Hands every song queued from `from` over to `to`, for a collection that got a new id.
    pub fn rename(&mut self, from: &O, to: &O) {
        let mut renamed = false;
        let entries = (self.past.iter_mut())
            .chain(self.current.as_mut())
            .chain(self.upcoming.iter_mut())
            .chain(self.source.iter_mut());
        for entry in entries.filter(|entry| entry.origin.as_ref() == Some(from)) {
            entry.origin = Some(to.clone());
            renamed = true;
        }
        if renamed {
            self.changed();
        }
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn past(&self) -> impl ExactSizeIterator<Item = &Track> {
        self.past.iter().map(|entry| entry.track.as_ref())
    }

    pub fn current(&self) -> Option<&Track> {
        self.current.as_ref().map(|entry| entry.track.as_ref())
    }

    /// The collection the current track was queued from. `None` while nothing plays or when the
    /// user added the current track on its own.
    pub fn origin(&self) -> Option<&O> {
        self.current.as_ref()?.origin.as_ref()
    }

    /// The occurrence identity of the song playing, independent of its queue position.
    pub fn current_uid(&self) -> Option<&str> {
        self.current.as_ref().map(|entry| entry.uid.as_str())
    }

    /// Every track the queue holds, for reading a remote queue without asking the provider
    /// again for what is already here.
    pub fn tracks(&self) -> impl Iterator<Item = &Track> {
        self.past
            .iter()
            .chain(self.current.as_ref())
            .chain(self.upcoming.iter())
            .map(|entry| entry.track.as_ref())
    }

    /// The underlying collection, retained while a hand-queued track is playing.
    pub fn context_origin(&self) -> Option<&O> {
        self.source.iter().find_map(|entry| entry.origin.as_ref())
    }

    /// Where the current track sits in the collection the queue was started from. `None` when it
    /// is not in that collection, as for a track queued by hand.
    pub fn place(&self) -> Option<usize> {
        let current = self.current.as_ref()?;
        self.source
            .iter()
            .position(|entry| entry.uid == current.uid)
    }

    /// The full upcoming play order, including recommendations.
    pub fn upcoming(&self) -> impl ExactSizeIterator<Item = &Track> {
        self.upcoming.iter().map(|entry| entry.track.as_ref())
    }

    /// How many playable songs are left before the recommendations. Songs that cannot play are
    /// skipped on the way, so a queue whose rest is all unavailable has nothing ahead.
    pub fn ahead(&self) -> usize {
        self.upcoming
            .iter()
            .filter(|entry| entry.kind != QueueKind::Suggested && entry.track.playable)
            .count()
    }

    pub fn similar(&self) -> impl Iterator<Item = &Track> {
        self.upcoming
            .iter()
            .filter(|entry| entry.kind == QueueKind::Suggested)
            .map(|entry| entry.track.as_ref())
    }

    pub fn kind(&self, position: QueuePosition) -> Option<QueueKind> {
        self.entry(position).map(|entry| entry.kind)
    }

    /// Whether the song at `position` is still to come and was lined up by the station `origin`,
    /// which is what `retune` replaces.
    pub fn lined_up_by(&self, position: QueuePosition, origin: &O) -> bool {
        position
            .upcoming()
            .and_then(|at| self.upcoming.get(at))
            .is_some_and(|entry| entry.lined_up_by(origin))
    }

    fn entry(&self, position: QueuePosition) -> Option<&Entry<O>> {
        match position {
            QueuePosition::Past(at) => self.past.get(at),
            QueuePosition::Current => self.current.as_ref(),
            QueuePosition::Upcoming(at) => self.upcoming.get(at),
        }
    }

    /// Resolves an occurrence identity without depending on a previously rendered index.
    pub fn position(&self, uid: &str) -> Option<QueuePosition> {
        if self.current_uid() == Some(uid) {
            return Some(QueuePosition::Current);
        }
        self.past
            .iter()
            .position(|entry| entry.uid == uid)
            .map(QueuePosition::Past)
            .or_else(|| {
                self.upcoming
                    .iter()
                    .position(|entry| entry.uid == uid)
                    .map(QueuePosition::Upcoming)
            })
    }

    pub fn uid(&self, position: QueuePosition) -> Option<&str> {
        self.entry(position).map(|entry| entry.uid.as_str())
    }

    /// Replaces the suggestions with `tracks` from the radio `origin`.
    pub fn suggest(&mut self, tracks: Vec<Track>, origin: O) {
        self.drop_suggested();
        self.suggested += 1;
        self.upcoming
            .extend(tagged(tracks, Some(origin), QueueKind::Suggested));
        self.changed();
    }

    /// Adds suggestions after the ones already there, for a station topped up before the queue
    /// has played through it.
    pub fn extend_similar(&mut self, tracks: Vec<Track>, origin: O) {
        if tracks.is_empty() {
            return;
        }
        self.upcoming
            .extend(tagged(tracks, Some(origin), QueueKind::Suggested));
        self.changed();
    }

    pub fn clear_similar(&mut self) {
        if !self.drop_suggested() {
            return;
        }
        self.suggested += 1;
        self.changed();
    }

    pub fn ids(&self) -> HashSet<String> {
        self.past
            .iter()
            .chain(self.current.as_ref())
            .chain(self.upcoming.iter())
            .filter_map(|entry| entry.track.id.clone())
            .collect()
    }

    pub fn remove_tracks(&mut self, ids: &[String]) -> bool {
        if ids.is_empty() {
            return false;
        }
        let matches = |entry: &Entry<O>| entry.track.id.as_ref().is_some_and(|id| ids.contains(id));
        let current_removed = self.current.as_ref().is_some_and(matches);
        if sift(
            &mut self.past,
            &mut self.current,
            &mut self.upcoming,
            &mut self.source,
            |entry| !matches(entry),
        ) {
            self.changed();
        }
        current_removed
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_none() && self.upcoming.is_empty()
    }

    pub fn has_next(&self) -> bool {
        !self.upcoming.is_empty()
    }

    /// Whether the track `next` would hand back is a radio suggestion rather than one the queue
    /// was started with.
    pub fn next_is_suggested(&self) -> bool {
        self.upcoming
            .front()
            .is_some_and(|entry| entry.kind == QueueKind::Suggested)
    }

    pub fn has_previous(&self) -> bool {
        !self.past.is_empty()
    }

    /// Drops everything queued, keeping the suggestions, and answers what it dropped so the
    /// owner can offer to put it back.
    pub fn clear_upcoming(&mut self) -> Vec<Removed<O>> {
        let mut removed = Vec::new();
        let mut kept = 0;
        self.upcoming.retain(|entry| {
            if entry.kind == QueueKind::Suggested {
                kept += 1;
                return true;
            }
            removed.push(Removed {
                entry: entry.clone(),
                index: kept,
                batch: self.suggested,
            });
            false
        });
        if !removed.is_empty() {
            self.changed();
        }
        removed
    }

    pub fn reordered(&self) -> bool {
        let sequence = self
            .past
            .iter()
            .chain(self.current.as_ref())
            .chain(self.upcoming.iter());

        !self.source.is_empty() && !in_order(sequence, &self.source)
    }

    pub fn reset(&mut self) -> Option<Track> {
        if self.source.is_empty() {
            return None;
        }

        let index = self.place().unwrap_or_default();
        let source = self.source.clone();
        self.fill(source, index)
    }

    /// Makes `tracks` the queue, all of them queued from `origin`, and plays the one at `index`.
    pub fn start(&mut self, tracks: Vec<Track>, index: usize, origin: Option<O>) -> Option<Track> {
        self.fill(tagged(tracks, origin, QueueKind::Context).collect(), index)
    }

    /// Rebuilds play order while retaining only collection entries for reset and unshuffle.
    fn fill(&mut self, entries: Vec<Entry<O>>, index: usize) -> Option<Track> {
        if index >= entries.len() {
            return None;
        }

        self.source = source_of(entries.iter().cloned());
        let mut past = entries;
        self.upcoming = past.split_off(index + 1).into();
        self.suggested += 1;
        self.current = past.pop();
        if self.shuffle {
            self.reorder();
            past.clear();
        }
        self.past = past;
        self.changed();
        self.current().cloned()
    }

    /// The upcoming tracks the listener or a collection put there, without the suggestions.
    pub fn chosen_upcoming(&self) -> impl Iterator<Item = &Track> {
        self.upcoming
            .iter()
            .filter(|entry| entry.kind != QueueKind::Suggested)
            .map(|entry| entry.track.as_ref())
    }

    /// Makes `tracks` what plays after the current track, as a Maple Session shares it. Local
    /// files and suggestions are never shared, so the ones here stay after them.
    pub fn share_upcoming(&mut self, tracks: Vec<Track>) {
        let origin = self.origin().cloned();
        let kept: Vec<_> = self
            .upcoming
            .drain(..)
            .filter(|entry| {
                entry.kind == QueueKind::Suggested
                    || entry.track.id.as_deref().is_some_and(music::is_local_id)
            })
            .collect();
        self.upcoming = tagged(tracks, origin, QueueKind::Context)
            .chain(kept)
            .collect();
        self.suggested += 1;
        self.changed();
    }

    /// Inserts hand-queued tracks at `placement`, keeping their order and provenance.
    pub fn insert(
        &mut self,
        tracks: impl IntoIterator<Item = Track>,
        origin: Option<O>,
        placement: QueuePlacement,
    ) {
        let (at, kind) = match placement {
            QueuePlacement::Next => (0, QueueKind::Queued),
            QueuePlacement::End => (self.manual_end(), QueueKind::Queued),
            // what plays once the collection has run out is not part of the hand-queued run
            QueuePlacement::Last => (self.context_end(), QueueKind::Context),
            QueuePlacement::Gap(gap) => {
                // a song dropped among the suggestions lands at the end of the queue instead
                let at = gap.min(self.context_end());
                let kind = match joins_manual(self.upcoming.iter(), at) {
                    true => QueueKind::Queued,
                    false => QueueKind::Context,
                };
                (at, kind)
            }
        };
        self.insert_entries(at, tagged(tracks, origin, kind));
        self.changed();
    }

    /// The gap right after the hand-queued run, where Add to queue puts a song. Hand-queued
    /// songs only ever sit in that run, which songs replayed from the history may precede.
    pub fn manual_end(&self) -> usize {
        self.upcoming
            .iter()
            .rposition(|entry| entry.kind == QueueKind::Queued)
            .map_or(0, |at| at + 1)
    }

    /// Adds the next stretch of the station the queue was started from, both to the source and
    /// after what is queued.
    pub fn extend_context(&mut self, tracks: Vec<Track>, origin: O) {
        let at = self.context_end();
        let entries: Vec<Entry<O>> = tagged(tracks, Some(origin), QueueKind::Context).collect();
        self.source.extend(entries.iter().cloned());
        self.insert_entries(at, entries);
        self.changed();
    }

    /// Tunes the station `origin` the queue was started from to another mix of it: what it had
    /// lined up after the current song makes way for `tracks`, without those the queue still
    /// holds. Everything played, songs the listener queued and the suggestions stay.
    pub fn retune(&mut self, mut tracks: Vec<Track>, origin: O) {
        let played: HashSet<String> = self
            .past
            .iter()
            .chain(self.current.as_ref())
            .map(|entry| entry.uid.clone())
            .collect();
        let stays = |entry: &Entry<O>| !entry.lined_up_by(&origin) || played.contains(&entry.uid);
        self.upcoming.retain(stays);
        self.source.retain(stays);
        unheard(&mut tracks, &self.ids());
        self.extend_context(tracks, origin);
    }

    /// Inserts `entries` at `at`, keeping their order.
    fn insert_entries(&mut self, at: usize, entries: impl IntoIterator<Item = Entry<O>>) {
        for (offset, entry) in entries.into_iter().enumerate() {
            self.upcoming.insert(at + offset, entry);
        }
    }

    /// The gap before trailing recommendations, even after earlier recommendations were replayed.
    fn context_end(&self) -> usize {
        self.upcoming
            .iter()
            .rposition(|entry| entry.kind != QueueKind::Suggested)
            .map_or(0, |at| at + 1)
    }

    /// Moves a song to `gap`. Landing inside or right after the hand-queued run joins it and
    /// leaving that run leaves it, and a suggestion dragged ahead of the queue's end becomes part
    /// of the queue, so the next radio refill keeps it.
    pub fn move_upcoming_to_gap(&mut self, from: usize, gap: usize) {
        // only a suggestion moves among the suggestions, anything else stops at the queue's end
        let gap = match self.upcoming.get(from).map(|entry| entry.kind) {
            Some(QueueKind::Suggested) | None => gap,
            Some(_) => gap.min(self.context_end()),
        };
        let to = gap_target(from, gap, self.upcoming.len());
        if !move_item(&mut self.upcoming, from, to) {
            return;
        }
        let others = self
            .upcoming
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != to)
            .map(|(_, entry)| entry);
        let joins = joins_manual(others, to);
        let in_body = self
            .upcoming
            .iter()
            .skip(to + 1)
            .any(|entry| entry.kind != QueueKind::Suggested);
        if let Some(entry) = self.upcoming.get_mut(to) {
            entry.kind = match (joins, entry.kind) {
                (true, _) => QueueKind::Queued,
                (false, QueueKind::Queued) => QueueKind::Context,
                (false, QueueKind::Suggested) if in_body => QueueKind::Context,
                (false, kind) => kind,
            };
            // a hand-queued song is no longer the collection's, or a reshuffle would bring it
            // back from the collection a second time
            if entry.kind == QueueKind::Queued {
                let uid = entry.uid.clone();
                self.source.retain(|kept| kept.uid != uid);
            }
        }
        self.changed();
    }

    /// Removes an upcoming song or suggestion and answers it with its position, for Undo.
    pub fn remove(&mut self, position: QueuePosition) -> Option<Removed<O>> {
        let QueuePosition::Upcoming(index) = position else {
            return None;
        };
        let entry = self.upcoming.remove(index)?;
        self.changed();
        Some(Removed {
            entry,
            index,
            batch: self.suggested,
        })
    }

    /// Restores removals newest first, clamping positions to today's queue. Occurrences already
    /// played and recommendations from a replaced batch are not restored.
    pub fn put_back(&mut self, removed: Vec<Removed<O>>) {
        // A reset or shuffle may have restored the same occurrence already. Identities
        // distinguish those from separate additions of the same song.
        let restoring: HashSet<_> = removed.iter().map(|taken| &taken.entry.uid).collect();
        self.upcoming
            .retain(|entry| !restoring.contains(&entry.uid));
        for Removed {
            entry,
            index,
            batch,
        } in removed.into_iter().rev()
        {
            if (entry.kind == QueueKind::Suggested && batch != self.suggested)
                || self.current_uid() == Some(&entry.uid)
                || self.past.iter().any(|played| played.uid == entry.uid)
            {
                continue;
            }
            self.upcoming.insert(index.min(self.upcoming.len()), entry);
        }
        self.changed();
    }

    /// Moves on to the next song and answers it, or nothing when the queue has run out.
    pub fn advance(&mut self) -> Option<Track> {
        let next = self.upcoming.pop_front()?;
        if let Some(played) = self.current.replace(next) {
            self.past.push(played);
        }
        self.changed();
        self.current().cloned()
    }

    /// Starts the queue over from its first song, for repeat all. What was queued by hand joins
    /// the collection it played in, so the next loop has no stale hand-queued run.
    pub fn rewind(&mut self) -> Option<Track> {
        self.drop_suggested();
        let mut entries = std::mem::take(&mut self.past);
        entries.extend(self.current.take());
        entries.extend(self.upcoming.drain(..));
        let mut entries = readmit(entries, &self.source);
        for entry in &mut entries {
            entry.kind = QueueKind::Context;
        }
        self.fill(entries, 0)
    }

    pub fn previous(&mut self) -> Option<Track> {
        let index = self.past.iter().rposition(|entry| entry.track.playable)?;
        self.select(QueuePosition::Past(index))
    }

    /// Selects a song in play order. Replaying history queues the interrupted songs first;
    /// selecting the collection preserves manual additions, while selecting a suggestion skips them.
    pub fn select(&mut self, position: QueuePosition) -> Option<Track> {
        match position {
            QueuePosition::Past(index) => {
                if !select_past(&mut self.past, &mut self.current, &mut self.upcoming, index) {
                    return None;
                }
            }
            QueuePosition::Upcoming(index) => {
                let preserve = self.upcoming.get(index)?.kind == QueueKind::Context;
                select_upcoming(
                    &mut self.past,
                    &mut self.current,
                    &mut self.upcoming,
                    index,
                    |entry| preserve && entry.kind == QueueKind::Queued,
                );
            }
            _ => return None,
        }
        self.changed();
        self.current().cloned()
    }
}

/// Whether a song put at `at` joins the hand-queued run in `upcoming`: inside it or right after
/// it, or at the very top when there is no run.
fn joins_manual<'a, O: 'a>(upcoming: impl Iterator<Item = &'a Entry<O>>, at: usize) -> bool {
    let run = upcoming
        .enumerate()
        .filter(|(_, entry)| entry.kind == QueueKind::Queued)
        .fold(None, |run, (index, _)| match run {
            None => Some((index, index)),
            Some((first, _)) => Some((first, index)),
        });
    match run {
        Some((first, last)) => (first..=last + 1).contains(&at),
        None => at == 0,
    }
}

/// Makes a fresh identity for a newly queued occurrence, never for a change of position.
fn queue_uid() -> String {
    format!("maple-{:016x}", fastrand::u64(..))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::time::Duration;

    use music::{ArtistRef, Track};

    use super::{
        Entry, gap_target, hydrate, in_order, local, move_item, record, restore, scramble,
        select_past, select_upcoming, sift, stub, trim,
    };

    fn track(id: &str) -> Track {
        Track {
            id: Some(id.to_owned()),
            name: id.to_owned(),
            playable: true,
            duration: Duration::from_secs(180),
            ..Default::default()
        }
    }

    fn entry(id: &str) -> Entry<()> {
        Entry {
            uid: format!("test-{id}"),
            track: Arc::new(track(id)),
            origin: None,
            kind: super::QueueKind::Context,
        }
    }

    fn ids(entries: &VecDeque<Entry<()>>) -> Vec<String> {
        entries
            .iter()
            .map(|entry| entry.track.name.clone())
            .collect::<Vec<_>>()
    }

    fn listing(count: usize) -> Vec<Entry<()>> {
        (0..count).map(|index| entry(&index.to_string())).collect()
    }

    #[test]
    fn scrambling_keeps_every_track() {
        let source = listing(20);
        let mut upcoming = VecDeque::new();

        scramble(&mut upcoming, &source, None);

        let mut seen = ids(&upcoming);
        let mut expected = ids(&source.iter().cloned().collect());
        seen.sort();
        expected.sort();
        assert_eq!(seen, expected);
    }

    #[test]
    fn restoring_returns_the_source_order() {
        let source = listing(20);
        let mut upcoming: VecDeque<Entry<()>> = source.iter().cloned().collect();

        scramble(&mut upcoming, &source, None);
        restore(&mut upcoming, &source, None);

        assert_eq!(ids(&upcoming), ids(&source.iter().cloned().collect()));
    }

    #[test]
    fn restoring_puts_unknown_tracks_last() {
        let source = vec![entry("a"), entry("b"), entry("c")];
        let mut upcoming = VecDeque::from(vec![
            entry("queued-one"),
            entry("c"),
            entry("queued-two"),
            entry("a"),
        ]);

        restore(&mut upcoming, &source, None);

        assert_eq!(ids(&upcoming), ["a", "b", "c", "queued-one", "queued-two"]);
    }

    #[test]
    fn restoring_keeps_both_copies_of_a_repeated_track() {
        let copy = |uid: &str| Entry {
            uid: uid.to_owned(),
            ..entry("a")
        };
        let source = vec![copy("first"), entry("b"), copy("second")];
        let mut upcoming = VecDeque::from(vec![copy("second"), copy("first"), entry("b")]);

        restore(&mut upcoming, &source, None);

        let uids: Vec<_> = upcoming.iter().map(|entry| entry.uid.as_str()).collect();
        assert_eq!(uids, ["first", "test-b", "second"]);
    }

    #[test]
    fn restoring_continues_after_the_current_track() {
        let source = listing(12);
        let mut upcoming: VecDeque<Entry<()>> = source.iter().cloned().collect();

        scramble(&mut upcoming, &source, Some(&source[8]));
        restore(&mut upcoming, &source, Some(&source[8]));

        assert_eq!(ids(&upcoming), ids(&source[9..].iter().cloned().collect()));
    }

    #[test]
    fn spots_a_reordered_queue() {
        let source = [1, 2, 3, 4];

        assert!(in_order([1, 2, 3, 4].iter(), &source));
        assert!(!in_order([1, 3, 2, 4].iter(), &source));
        assert!(!in_order([1, 2, 3].iter(), &source));
        assert!(!in_order([1, 2, 3, 4, 5].iter(), &source));
    }

    #[test]
    fn moves_items_in_both_directions() {
        let mut items = VecDeque::from([1, 2, 3, 4]);

        assert!(move_item(&mut items, 0, 2));
        assert_eq!(items, [2, 3, 1, 4]);
        assert!(move_item(&mut items, 3, 1));
        assert_eq!(items, [2, 4, 3, 1]);
    }

    #[test]
    fn ignores_invalid_moves() {
        let mut items = VecDeque::from([1, 2, 3]);

        assert!(!move_item(&mut items, 1, 1));
        assert!(!move_item(&mut items, 3, 0));
        assert!(!move_item(&mut items, 0, 3));
        assert_eq!(items, [1, 2, 3]);
    }

    #[test]
    fn selecting_past_rebuilds_the_queue_from_that_track() {
        let mut past = vec![entry("1"), entry("2"), entry("3")];
        let mut current = Some(entry("4"));
        let mut queued = entry("5");
        queued.kind = super::QueueKind::Queued;
        let mut upcoming = VecDeque::from([queued, entry("6")]);

        assert!(select_past(&mut past, &mut current, &mut upcoming, 1));
        assert_eq!(past, [entry("1")]);
        assert_eq!(current, Some(entry("2")));
        assert_eq!(ids(&upcoming), ["3", "4", "5", "6"]);
        assert_eq!(
            upcoming.iter().map(|entry| entry.kind).collect::<Vec<_>>(),
            [
                super::QueueKind::Context,
                super::QueueKind::Context,
                super::QueueKind::Queued,
                super::QueueKind::Context
            ]
        );
    }

    #[test]
    fn selecting_invalid_past_track_keeps_the_queue() {
        let mut past = vec![1, 2];
        let mut current = Some(3);
        let mut upcoming = VecDeque::from([4, 5]);

        assert!(!select_past(&mut past, &mut current, &mut upcoming, 2));
        assert_eq!(past, [1, 2]);
        assert_eq!(current, Some(3));
        assert_eq!(upcoming, [4, 5]);
    }

    #[test]
    fn selecting_upcoming_drops_skipped_tracks_instead_of_the_past() {
        let mut past = vec![1];
        let mut current = Some(2);
        let mut upcoming = VecDeque::from([3, 4, 5]);

        assert!(select_upcoming(
            &mut past,
            &mut current,
            &mut upcoming,
            1,
            |_| false
        ));
        assert_eq!(past, [1, 2]);
        assert_eq!(current, Some(4));
        assert_eq!(upcoming, [5]);

        // Selecting collection playback keeps explicit additions available afterwards.
        let mut past = vec![1];
        let mut current = Some(2);
        let mut upcoming = VecDeque::from([3, 4, 5, 6]);
        assert!(select_upcoming(
            &mut past,
            &mut current,
            &mut upcoming,
            2,
            |entry| *entry == 3
        ));
        assert_eq!(past, [1, 2]);
        assert_eq!(current, Some(5));
        assert_eq!(upcoming, [3, 6]);
    }

    #[test]
    fn jumping_ahead_keeps_skipped_songs_out_of_the_history() {
        let names = |order: &super::Order<()>| {
            order
                .past()
                .map(|track| track.name.clone())
                .collect::<Vec<_>>()
        };
        let mut order = super::Order::<()>::new(false);
        let tracks = ["1", "2", "3", "4", "5"].map(track).to_vec();
        order.start(tracks, 0, None);

        let jumped = order.select(super::QueuePosition::Upcoming(2));

        assert_eq!(jumped.map(|track| track.name), Some("4".to_owned()));
        assert_eq!(names(&order), ["1"]);
        let upcoming: Vec<_> = order.upcoming().map(|track| track.name.clone()).collect();
        assert_eq!(upcoming, ["5"]);

        // repeat all still loops the whole collection, the skipped songs included
        order.advance();
        order.rewind();
        let looped: Vec<_> = order.tracks().map(|track| track.name.clone()).collect();
        assert_eq!(looped, ["1", "2", "3", "4", "5"]);
    }

    #[test]
    fn selecting_invalid_upcoming_track_keeps_the_queue() {
        let mut past = vec![1];
        let mut current = Some(2);
        let mut upcoming = VecDeque::from([3, 4]);

        assert!(!select_upcoming(
            &mut past,
            &mut current,
            &mut upcoming,
            2,
            |_| false
        ));
        assert_eq!(past, [1]);
        assert_eq!(current, Some(2));
        assert_eq!(upcoming, [3, 4]);
    }

    #[test]
    fn converts_gaps_to_insertion_indices() {
        assert_eq!(gap_target(0, 3, 4), 2);
        assert_eq!(gap_target(0, 4, 4), 3);
        assert_eq!(gap_target(3, 1, 4), 1);
        assert_eq!(gap_target(2, 0, 4), 0);
        assert_eq!(gap_target(1, 1, 4), 1);
        assert_eq!(gap_target(1, 2, 4), 1);
        assert_eq!(gap_target(0, 10, 4), 3);
    }

    #[test]
    fn gap_moves_match_visual_positions() {
        let mut items = VecDeque::from([1, 2, 3, 4]);

        let to = gap_target(0, 3, items.len());
        assert!(move_item(&mut items, 0, to));
        assert_eq!(items, [2, 3, 1, 4]);

        let to = gap_target(3, 0, items.len());
        assert!(move_item(&mut items, 3, to));
        assert_eq!(items, [4, 2, 3, 1]);

        let to = gap_target(1, 2, items.len());
        assert!(!move_item(&mut items, 1, to));
        assert_eq!(items, [4, 2, 3, 1]);
    }

    #[test]
    fn a_saved_track_keeps_what_the_player_bar_shows() {
        let mut source = track("abc");
        source.artists = "One, Two".to_owned();
        source.artist_refs = vec![
            ArtistRef {
                name: "One".to_owned(),
                id: Some("a1".to_owned()),
                channel: false,
            },
            ArtistRef {
                name: "Two".to_owned(),
                id: None,
                channel: false,
            },
        ];
        source.album = "Album".to_owned();
        source.album_id = Some("al".to_owned());
        source.cover = Some("https://cover".to_owned());
        source.explicit = true;

        let saved = stub(&source).expect("a track with an id");
        let json = serde_json::to_string(&saved).expect("a serializable stub");
        let restored = hydrate(serde_json::from_str(&json).expect("a readable stub"));

        assert_eq!(restored.id, source.id);
        assert_eq!(restored.name, source.name);
        assert_eq!(restored.artists, source.artists);
        assert_eq!(restored.artist_refs, source.artist_refs);
        assert_eq!(restored.album, source.album);
        assert_eq!(restored.album_id, source.album_id);
        assert_eq!(restored.cover, source.cover);
        assert_eq!(restored.duration, source.duration);
        assert!(restored.explicit);
        assert!(restored.playable);
    }

    #[test]
    fn a_track_without_an_id_is_never_saved() {
        let mut orphan = track("abc");
        orphan.id = None;

        assert!(stub(&orphan).is_none());
    }

    #[test]
    fn a_record_caps_the_history_and_the_queue() {
        let past = listing(60);
        let mut upcoming = listing(300);
        upcoming[1].kind = super::QueueKind::Queued;
        let current = entry("now");

        let resume = record("youtube", &past, Some(&current), upcoming.iter());

        assert_eq!(resume.provider, "youtube");
        assert_eq!(resume.position, 0.);
        assert_eq!(resume.current.map(|stub| stub.id), Some("now".to_owned()));
        assert_eq!(resume.past.len(), 20);
        assert_eq!(resume.past.first().map(|stub| stub.id.as_str()), Some("40"));
        assert_eq!(resume.upcoming.len(), 200);
        assert_eq!(resume.upcoming[0].kind, super::QueueKind::Context);
        assert_eq!(resume.upcoming[1].kind, super::QueueKind::Queued);
        assert_eq!(
            resume.upcoming.first().map(|stub| stub.id.as_str()),
            Some("0")
        );
    }

    #[test]
    fn sifting_keeps_only_what_is_wanted() {
        let mut past = vec![1, 2, 3];
        let mut current = Some(4);
        let mut upcoming = VecDeque::from([5, 6]);
        let mut source = vec![1, 2, 3, 4, 5, 6];

        assert!(sift(
            &mut past,
            &mut current,
            &mut upcoming,
            &mut source,
            |item| item % 2 == 0
        ));
        assert_eq!(past, [2]);
        assert_eq!(current, Some(4));
        assert_eq!(upcoming, [6]);
        assert_eq!(source, [2, 4, 6]);
    }

    #[test]
    fn sifting_reports_an_untouched_queue() {
        let mut past = vec![1];
        let mut current = Some(2);
        let mut upcoming = VecDeque::from([3]);
        let mut source = vec![1, 2, 3];

        assert!(!sift(
            &mut past,
            &mut current,
            &mut upcoming,
            &mut source,
            |_| true
        ));
        assert_eq!(past, [1]);
        assert_eq!(current, Some(2));
        assert_eq!(upcoming, [3]);
    }

    #[test]
    fn signing_out_leaves_only_imported_tracks() {
        let imported = format!("{}song.flac", music::LOCAL_TRACK_PREFIX);
        let mut past = vec![track("streamed"), track(&imported)];
        let mut current = Some(track("playing"));
        let mut upcoming = VecDeque::from([track("next"), track(&imported)]);
        let mut source = vec![track("streamed"), track(&imported)];

        assert!(sift(
            &mut past,
            &mut current,
            &mut upcoming,
            &mut source,
            local
        ));
        assert_eq!(past.len(), 1);
        assert!(current.is_none());
        assert_eq!(upcoming.len(), 1);
        assert_eq!(source.len(), 1);
        assert!(past.iter().chain(&source).all(local));
    }

    #[test]
    fn an_imported_track_outlives_the_session() {
        let imported = format!("{}song.flac", music::LOCAL_TRACK_PREFIX);
        let mut past = Vec::new();
        let mut current = Some(track(&imported));
        let mut upcoming = VecDeque::new();
        let mut source = Vec::new();

        assert!(!sift(
            &mut past,
            &mut current,
            &mut upcoming,
            &mut source,
            local
        ));
        assert!(current.is_some());
    }

    #[test]
    fn trimming_drops_the_oldest_history() {
        let mut past = vec![1, 2, 3, 4, 5];

        trim(&mut past, 3);
        assert_eq!(past, [3, 4, 5]);

        trim(&mut past, 3);
        assert_eq!(past, [3, 4, 5]);

        trim(&mut past, 0);
        assert!(past.is_empty());
    }
}
