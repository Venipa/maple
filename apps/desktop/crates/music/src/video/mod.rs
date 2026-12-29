//! The picture of a music video, beside the sound rather than in front of it. The engine stays
//! the one clock and the only audio path: this lane only reads [`Clock`], so a stall, a broken
//! stream or a decoder that will not open costs the picture and never the music.
//!
//! The stream is fetched one DASH segment at a time, a few segments ahead of the playhead, and
//! held in memory only. The OS decoder turns each H.264 access unit into NV12, which is scaled to
//! the slot it is drawn in and queued as BGRA for whoever paints it.
//!
//! [`VideoDecoder`] is what a backend implements. Windows uses Media Foundation, macOS
//! VideoToolbox and Linux the system's FFmpeg. Other systems have none yet, so [`SUPPORTED`] is
//! false there and the lane never starts.

mod convert;
mod mp4;

#[cfg(target_os = "linux")]
mod ffmpeg;
#[cfg(windows)]
mod media_foundation;
#[cfg(target_os = "macos")]
mod video_toolbox;

use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context as _, Result, bail};
use async_trait::async_trait;
use bytes::Bytes;

use mp4::Segment;
pub use mp4::{Avc, Sample, Track};

use crate::{Clock, VideoSource};

/// Whether this system has a video decoder at all.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "macos", target_os = "linux"));

/// How many segments are held ahead of the one being decoded. YouTube cuts video into segments
/// of about five seconds, so this is some twenty-five seconds of picture.
const AHEAD: usize = 5;
/// How long the decoder may wait on a segment before the log calls it a stall.
const STALL_LOG: Duration = Duration::from_millis(100);
/// How many decoded pictures wait for their time. A third of a second at 30 fps.
const FRAMES: usize = 10;
/// How far the clock may run past the newest decoded picture, or back before the oldest
/// queued one, before the lane counts it as a seek and starts again from the right segment.
const JUMP_AHEAD: Duration = Duration::from_millis(1000);
const JUMP_BACK: Duration = Duration::from_millis(1000);
/// How long a picture may be late and still be queued.
const SLACK: Duration = Duration::from_millis(40);
/// How long the decode thread naps when there is nothing for it to do.
const NAP: Duration = Duration::from_millis(8);
/// The time between a sample being drawn and being heard, where the output does not say its own.
/// shortcut: a guess; measure it from cpal's output timestamps once the picture is seen to lead
/// the sound there.
const OUTPUT_LATENCY: Duration = Duration::from_millis(40);

/// A decoded picture, BGRA, with when it is shown.
#[derive(Clone)]
pub struct Frame {
    pub pts: Duration,
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// A decoded picture as a decoder holds it, borrowed for as long as the converter reads it:
/// a luma plane and an interleaved chroma plane at half size.
pub struct Nv12<'a> {
    pub pts: Duration,
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub y_stride: usize,
    pub uv: &'a [u8],
    pub uv_stride: usize,
}

/// Where a decoder hands its pictures, in presentation order.
pub type Emit<'a> = dyn FnMut(Nv12<'_>) + 'a;

/// An H.264 decoder of one track. It takes access units in decode order and hands back
/// pictures in presentation order once they are ready, which with B-frames is a few units
/// later.
/// Each one is made on the decode thread and stays there, as COM objects want.
pub trait VideoDecoder {
    /// What the logs call it, with whether it runs on the GPU.
    fn name(&self) -> String;
    fn decode(&mut self, sample: &Sample, emit: &mut Emit<'_>) -> Result<()>;
    /// Says that pictures before `at` are thrown away, so a decoder that pays to read a picture
    /// back may hand those out with empty planes.
    fn skip_to(&mut self, _at: Duration) {}
    /// Hands back the pictures still held, at the end of the stream.
    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<()>;
    /// Drops everything held, before decoding from another keyframe.
    fn reset(&mut self) -> Result<()>;
}

/// Hands out byte ranges of one video file, inclusive at both ends. A provider implements it
/// over its own requests, with whatever renewal its urls need.
#[async_trait]
pub trait Ranges: Send {
    async fn range(&mut self, start: u64, end: u64) -> Result<Bytes>;
}

/// A video stream ready to be fetched: what it is and how to ask for its bytes.
pub struct VideoFeed {
    pub source: VideoSource,
    pub ranges: Box<dyn Ranges>,
}

/// The decoder this system offers for `track`.
pub fn decoder(track: &Track) -> Result<Box<dyn VideoDecoder>> {
    #[cfg(windows)]
    return Ok(Box::new(media_foundation::Decoder::new(track)?));
    #[cfg(target_os = "macos")]
    return Ok(Box::new(video_toolbox::Decoder::new(track)?));
    #[cfg(target_os = "linux")]
    return Ok(Box::new(ffmpeg::Decoder::new(track)?));
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    {
        let _ = track;
        bail!("video is not supported on this system yet")
    }
}

/// A playing video: the fetch on tokio, the decode on its own thread, and the queue of
/// pictures between them and the painter. Dropping it stops both.
pub struct Lane {
    shared: Arc<Shared>,
    /// The sound's clock, read for how long the output holds what it has drawn.
    clock: Clock,
    pub width: u32,
    pub height: u32,
}

/// What the fetch, the decode thread and the painter share.
struct Shared {
    /// The track the picture belongs to, as the clock names it.
    id: String,
    held: Mutex<Held>,
    arrived: Condvar,
    wanted: tokio::sync::Notify,
    /// Told when the decoder moves to another place, so a fetch for the old one stops.
    moved: tokio::sync::Notify,
    frames: Mutex<VecDeque<Frame>>,
    /// The most the picture is drawn at, width in the high half and height in the low.
    fit: AtomicU64,
    stop: AtomicBool,
    /// Whether nobody is looking, so decoding waits. The buffer and the decoder stay.
    paused: AtomicBool,
}

/// The segments fetched and not yet decoded.
#[derive(Default)]
struct Held {
    /// The segment the decoder reads next. The fetch keeps the ones from here to `AHEAD` on.
    want: usize,
    /// Whether `want` is known yet. Until the clock says where playback is, nothing is fetched,
    /// so a swap halfway through a song does not first download its opening segments.
    placed: bool,
    segments: BTreeMap<usize, Bytes>,
    failed: Option<String>,
}

impl Lane {
    /// Fetches the head of `feed` and starts the picture for `id` following `clock`, the decoder
    /// opening on the lane's own thread. Must run on tokio, where the fetch is spawned.
    pub async fn open(id: &str, mut feed: VideoFeed, clock: Clock) -> Result<Self> {
        let opened = Instant::now();
        let head_end = feed
            .source
            .index_range
            .or(feed.source.init_range)
            .map(|(_, end)| end)
            .context("the video stream says nothing of where its index is")?;
        let head = feed.ranges.range(0, head_end).await?;
        let track = Track::read(&head)?;
        let segments: Arc<[Segment]> = mp4::index(&head, &track).into();
        if segments.is_empty() {
            bail!("the video stream has no segment index");
        }
        log::debug!(
            "video: {id} head of {} bytes, {} segments, in {:?}",
            head.len(),
            segments.len(),
            opened.elapsed()
        );
        let mut held = Held::default();
        if let Some((playing, position)) = clock.now()
            && playing == id
        {
            held.want = segment_at(&segments, heard(&clock, position));
            held.placed = true;
        }
        let shared = Arc::new(Shared {
            id: id.to_owned(),
            held: Mutex::new(held),
            arrived: Condvar::new(),
            wanted: tokio::sync::Notify::new(),
            moved: tokio::sync::Notify::new(),
            frames: Mutex::new(VecDeque::new()),
            fit: AtomicU64::new(0),
            stop: AtomicBool::new(false),
            paused: AtomicBool::new(false),
        });
        tokio::spawn(fetch(shared.clone(), feed.ranges, segments.clone()));
        let lane = Self {
            shared: shared.clone(),
            clock: clock.clone(),
            width: track.width,
            height: track.height,
        };
        thread::Builder::new()
            .name("maple-video".into())
            .spawn(move || match decoder(&track) {
                Ok(decoder) => {
                    log::debug!("video: decoder open {:?} after opening", opened.elapsed());
                    decode(shared, track, segments, clock, decoder, opened)
                }
                Err(error) => shared.fail(format!("cannot open a decoder: {error:#}")),
            })
            .context("cannot start the video thread")?;
        Ok(lane)
    }

    /// The picture due at `position`, when a newer one than last time is due. Older ones are
    /// dropped. `None` keeps whatever is on screen, which is how a pause holds its picture.
    pub fn frame_at(&self, position: Duration) -> Option<Frame> {
        let mut frames = self
            .shared
            .frames
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        pick(&mut frames, heard(&self.clock, position))
    }

    /// The most the picture is drawn at in device pixels. Pictures are scaled down to it.
    pub fn fit(&self, width: u32, height: u32) {
        self.shared.fit.store(
            (u64::from(width) << 32) | u64::from(height),
            Ordering::Relaxed,
        );
    }

    /// Holds the decoding while the picture is not on screen. On resume the clock has moved on,
    /// which reads as a seek, so decoding picks up from the segment under it.
    pub fn pause(&self, paused: bool) {
        self.shared.paused.store(paused, Ordering::Relaxed);
    }

    /// Why the picture stopped, once it has.
    pub fn failed(&self) -> Option<String> {
        self.shared.held().failed.clone()
    }
}

impl Drop for Lane {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.shared.wanted.notify_one();
        self.shared.moved.notify_waiters();
        self.shared.arrived.notify_all();
    }
}

impl Shared {
    fn held(&self) -> std::sync::MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn fail(&self, why: String) {
        log::warn!("video: {why}");
        self.held().failed.get_or_insert(why);
        self.arrived.notify_all();
    }
}

/// Fetches the segments the decoder will want next, `AHEAD` of them, and drops none itself:
/// the decoder takes each one it reads, and a seek clears what is outside the new window.
async fn fetch(shared: Arc<Shared>, mut ranges: Box<dyn Ranges>, segments: Arc<[Segment]>) {
    loop {
        let wanted = shared.wanted.notified();
        let moved = shared.moved.notified();
        if shared.stopped() {
            return;
        }
        let next = {
            let held = shared.held();
            (held.want..(held.want + AHEAD).min(segments.len()))
                .find(|index| held.placed && !held.segments.contains_key(index))
        };
        let Some(index) = next else {
            wanted.await;
            continue;
        };
        let segment = segments[index];
        let fetched = Instant::now();
        let mut range = Box::pin(ranges.range(segment.start, segment.end));
        let mut moved = Box::pin(moved);
        let bytes = loop {
            tokio::select! {
                bytes = &mut range => break Some(bytes),
                () = &mut moved => {
                    moved = Box::pin(shared.moved.notified());
                    let held = shared.held();
                    // A seek left this segment behind, or the lane is gone: stop asking.
                    if shared.stopped() || !(held.want..held.want + AHEAD).contains(&index) {
                        break None;
                    }
                }
            }
        };
        drop(range);
        let Some(bytes) = bytes else { continue };
        log::debug!(
            "video: {} segment {index} of {} bytes in {:?}",
            shared.id,
            segment.end - segment.start + 1,
            fetched.elapsed()
        );
        match bytes {
            Ok(bytes) => {
                let mut held = shared.held();
                if (held.want..held.want + AHEAD).contains(&index) {
                    held.segments.insert(index, bytes);
                }
                drop(held);
                shared.arrived.notify_all();
            }
            Err(error) => return shared.fail(format!("cannot fetch the video: {error:#}")),
        }
    }
}

/// Decodes the segment under the clock one access unit at a time, keeping `FRAMES` pictures
/// queued. A clock that jumps, which is a seek, restarts it from the segment at the new place.
fn decode(
    shared: Arc<Shared>,
    track: Track,
    segments: Arc<[Segment]>,
    clock: Clock,
    mut decoder: Box<dyn VideoDecoder>,
    opened: Instant,
) {
    log::debug!(
        "video: {} {}x{} decoding with {}, shown {:?} behind what the output draws",
        shared.id,
        track.width,
        track.height,
        decoder.name(),
        clock.latency().unwrap_or(OUTPUT_LATENCY)
    );
    let mut next: Option<usize> = None;
    let mut pending: VecDeque<Sample> = VecDeque::new();
    let mut decoded: Option<Duration> = None;
    let mut flushed = false;
    // When the lane opened, until its first picture is queued, for the log.
    let mut first = Some(opened);
    // Since when the decoder has waited on a segment that has not arrived.
    let mut starved: Option<Instant> = None;
    while !shared.stopped() && shared.held().failed.is_none() {
        if shared.paused.load(Ordering::Relaxed) {
            thread::sleep(NAP * 4);
            continue;
        }
        let position = match clock.now() {
            Some((id, position)) if id == shared.id => heard(&clock, position),
            _ => {
                thread::sleep(NAP);
                continue;
            }
        };
        let front = shared
            .frames
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .front()
            .map(|frame| frame.pts);
        let index = segment_at(&segments, position);
        let reached = next.is_some_and(|next| index < next);
        if next.is_none() || jumped(position, front, decoded, reached) {
            next = Some(index);
            pending.clear();
            decoded = None;
            flushed = false;
            if let Err(error) = decoder.reset() {
                return shared.fail(format!("cannot reset the decoder: {error:#}"));
            }
            shared
                .frames
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
            let mut held = shared.held();
            let moved = held.placed && held.want != index;
            held.want = index;
            held.placed = true;
            held.segments
                .retain(|&kept, _| (index..index + AHEAD).contains(&kept));
            drop(held);
            if moved {
                shared.moved.notify_waiters();
            }
            shared.wanted.notify_one();
        }
        let queued = shared
            .frames
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        if queued >= FRAMES {
            thread::sleep(NAP);
            continue;
        }
        let due = position.saturating_sub(SLACK);
        decoder.skip_to(due);
        let mut emit = |picture: Nv12<'_>| {
            decoded = Some(decoded.map_or(picture.pts, |at| at.max(picture.pts)));
            if picture.pts < due {
                return;
            }
            let fit = shared.fit.load(Ordering::Relaxed);
            let frame = convert::to_bgra(&picture, ((fit >> 32) as u32, fit as u32));
            if let Some(opened) = first.take() {
                log::debug!(
                    "video: {} first picture {:?} after opening",
                    shared.id,
                    opened.elapsed()
                );
            }
            shared
                .frames
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_back(frame);
        };
        if let Some(sample) = pending.pop_front() {
            if let Err(error) = decoder.decode(&sample, &mut emit) {
                return shared.fail(format!("cannot decode the video: {error:#}"));
            }
            continue;
        }
        let Some(index) = next else { continue };
        if index >= segments.len() {
            if !flushed {
                flushed = true;
                if let Err(error) = decoder.flush(&mut emit) {
                    return shared.fail(format!("cannot finish the video: {error:#}"));
                }
            }
            thread::sleep(NAP);
            continue;
        }
        let mut held = shared.held();
        let Some(bytes) = held.segments.remove(&index) else {
            starved.get_or_insert_with(Instant::now);
            let _ = shared
                .arrived
                .wait_timeout(held, NAP * 4)
                .unwrap_or_else(PoisonError::into_inner);
            continue;
        };
        held.want = index + 1;
        drop(held);
        if let Some(since) = starved.take()
            && since.elapsed() > STALL_LOG
        {
            log::debug!(
                "video: {} waited {:?} for segment {index}",
                shared.id,
                since.elapsed()
            );
        }
        shared.wanted.notify_one();
        next = Some(index + 1);
        match mp4::samples(&bytes, segments[index].start, &track) {
            Ok(samples) => pending.extend(samples),
            Err(error) => {
                return shared.fail(format!("cannot read video segment {index}: {error:#}"));
            }
        }
    }
}

/// Where the sound being heard is when `clock` reads `position`: what the output has drawn, less
/// what it still holds.
fn heard(clock: &Clock, position: Duration) -> Duration {
    position.saturating_sub(clock.latency().unwrap_or(OUTPUT_LATENCY))
}

/// The newest picture due at `at`, dropping every older one, or `None` when nothing new is due.
fn pick(frames: &mut VecDeque<Frame>, at: Duration) -> Option<Frame> {
    let mut found = None;
    while frames.front().is_some_and(|frame| frame.pts <= at) {
        found = frames.pop_front();
    }
    found
}

/// Whether the clock at `position` has left what the decoder is working on: past the newest
/// decoded picture by more than a stall explains, or back before the oldest queued one. Once the
/// decoder has `reached` the segment holding `position` it only has to catch up: starting that
/// segment again would put it just as far behind, and over and over.
fn jumped(
    position: Duration,
    front: Option<Duration>,
    decoded: Option<Duration>,
    reached: bool,
) -> bool {
    let behind = !reached && decoded.is_some_and(|decoded| position > decoded + JUMP_AHEAD);
    let back = front
        .or(decoded)
        .is_some_and(|front| position + JUMP_BACK < front);
    behind || back
}

/// The segment that holds `position`.
fn segment_at(segments: &[Segment], position: Duration) -> usize {
    segments
        .iter()
        .rposition(|segment| segment.time <= position)
        .unwrap_or(0)
}

/// The NAL units of `sample` with Annex B start codes in place of their length prefixes, and,
/// for a keyframe, the parameter sets in front: what the Media Foundation decoder takes.
#[cfg_attr(not(windows), allow(dead_code))]
fn annex_b(avc: &Avc, sample: &Sample) -> Vec<u8> {
    const START: [u8; 4] = [0, 0, 0, 1];
    let mut out = Vec::with_capacity(sample.data.len() + 64);
    if sample.keyframe {
        for set in avc.sps.iter().chain(&avc.pps) {
            out.extend_from_slice(&START);
            out.extend_from_slice(set);
        }
    }
    let mut at = 0;
    while at + avc.nal_length <= sample.data.len() {
        let length = sample.data[at..at + avc.nal_length]
            .iter()
            .fold(0usize, |length, byte| (length << 8) | usize::from(*byte));
        at += avc.nal_length;
        let Some(unit) = sample.data.get(at..at + length) else {
            break;
        };
        out.extend_from_slice(&START);
        out.extend_from_slice(unit);
        at += length;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(ms: u64) -> Frame {
        Frame {
            pts: Duration::from_millis(ms),
            width: 1,
            height: 1,
            bgra: vec![0; 4],
        }
    }

    #[test]
    fn the_newest_due_picture_wins_and_older_ones_go() {
        let mut frames: VecDeque<_> = [0, 33, 66, 100].into_iter().map(frame).collect();
        let shown = pick(&mut frames, Duration::from_millis(70)).unwrap();
        assert_eq!(shown.pts, Duration::from_millis(66));
        assert_eq!(frames.len(), 1);
        // nothing new is due while paused, so the picture on screen stays
        assert!(pick(&mut frames, Duration::from_millis(70)).is_none());
    }

    #[test]
    fn a_seek_reads_as_a_jump_and_a_stall_does_not() {
        let at = Duration::from_millis;
        assert!(!jumped(at(1_000), Some(at(1_030)), Some(at(1_300)), true));
        assert!(jumped(at(5_000), Some(at(1_030)), Some(at(1_300)), false));
        assert!(jumped(at(1_000), Some(at(30_000)), Some(at(30_300)), true));
        assert!(!jumped(at(1_000), None, None, false));
        // a seek into the middle of a segment, decoding from its start
        assert!(!jumped(at(9_000), None, Some(at(5_000)), true));
    }

    #[test]
    fn a_position_lands_in_the_segment_that_holds_it() {
        let segments = [0, 5, 10].map(|secs| Segment {
            start: 0,
            end: 0,
            time: Duration::from_secs(secs),
        });
        assert_eq!(segment_at(&segments, Duration::from_millis(7_500)), 1);
        assert_eq!(segment_at(&segments, Duration::from_secs(60)), 2);
        assert_eq!(segment_at(&segments, Duration::ZERO), 0);
    }

    #[test]
    fn length_prefixes_become_start_codes_with_the_sets_before_a_keyframe() {
        let avc = Avc {
            record: Vec::new(),
            nal_length: 4,
            sps: vec![vec![0x67, 1]],
            pps: vec![vec![0x68, 2]],
        };
        let sample = Sample {
            pts: Duration::ZERO,
            keyframe: true,
            data: vec![0, 0, 0, 2, 0x65, 9],
        };
        assert_eq!(
            annex_b(&avc, &sample),
            [
                0, 0, 0, 1, 0x67, 1, 0, 0, 0, 1, 0x68, 2, 0, 0, 0, 1, 0x65, 9
            ]
        );
    }
}
