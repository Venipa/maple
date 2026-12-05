//! The fragmented MP4 a DASH video stream is, read just far enough to hand H.264 access units
//! to a decoder: the `moov` for the track's timescale and `avcC`, then each `moof`/`mdat` pair
//! for its samples. Anything else in the file is skipped.

use std::time::Duration;

use anyhow::{Context as _, Result, bail};

/// The most samples one `trun` that relies on default sizes may list. A real fragment holds a
/// few seconds of frames, far below this.
const MAX_SAMPLES: usize = 1 << 16;

/// What the `moov` says about the video track.
#[derive(Clone, Debug)]
pub struct Track {
    pub id: u32,
    pub timescale: u32,
    pub width: u32,
    pub height: u32,
    pub avc: Avc,
    /// How far the edit list moves the media timeline back, in media units.
    shift: u64,
    defaults: Defaults,
}

/// The H.264 decoder configuration from `avcC`.
#[derive(Clone, Debug)]
pub struct Avc {
    /// The record as it is, which VideoToolbox takes whole.
    pub record: Vec<u8>,
    /// How many bytes stand before each NAL unit in a sample.
    pub nal_length: usize,
    pub sps: Vec<Vec<u8>>,
    pub pps: Vec<Vec<u8>>,
}

/// One access unit, NAL units length-prefixed as the file holds them.
#[derive(Clone, Debug)]
pub struct Sample {
    /// When it is shown, on the same timeline as the audio.
    pub pts: Duration,
    pub keyframe: bool,
    pub data: Vec<u8>,
}

/// The per-sample defaults from `trex`.
#[derive(Clone, Copy, Debug, Default)]
struct Defaults {
    duration: u32,
    size: u32,
    flags: u32,
}

/// One `moof`/`mdat` pair as the `sidx` lists it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The first byte of the pair in the file, and the last.
    pub start: u64,
    pub end: u64,
    /// When its first picture plays.
    pub time: Duration,
}

impl Track {
    /// Reads the video track from the head of a file, which holds `ftyp` and `moov`.
    pub fn read(head: &[u8]) -> Result<Self> {
        let moov = children(head)
            .find(|(kind, _)| kind == b"moov")
            .map(|(_, body)| body)
            .context("the stream has no moov in its head")?;
        let defaults = children(moov)
            .filter(|(kind, _)| kind == b"mvex")
            .flat_map(|(_, mvex)| children(mvex))
            .find(|(kind, _)| kind == b"trex")
            .and_then(|(_, trex)| {
                Some(Defaults {
                    duration: u32_at(trex, 12)?,
                    size: u32_at(trex, 16)?,
                    flags: u32_at(trex, 20)?,
                })
            })
            .unwrap_or_default();
        children(moov)
            .filter(|(kind, _)| kind == b"trak")
            .find_map(|(_, trak)| video_track(trak, defaults))
            .context("the stream has no h.264 video track")
    }
}

/// Every segment the `sidx` in the head of a file lists, in order. Empty when the head has
/// no index, which a DASH stream always carries.
pub fn index(head: &[u8], track: &Track) -> Vec<Segment> {
    let mut at = 0usize;
    for (kind, body) in children(head) {
        let size = u32_at(head, at).unwrap_or(0) as usize;
        at += size;
        if kind != *b"sidx" {
            continue;
        }
        return sidx(body, at as u64, track).unwrap_or_default();
    }
    Vec::new()
}

/// The segments of a `sidx` body whose box ends at byte `end`.
fn sidx(body: &[u8], end: u64, track: &Track) -> Option<Vec<Segment>> {
    let version = *body.first()?;
    let timescale = u64::from(u32_at(body, 8)?.max(1));
    let (earliest, first, mut at) = match version {
        1 => (
            u64::from_be_bytes(body.get(12..20)?.try_into().ok()?),
            u64::from_be_bytes(body.get(20..28)?.try_into().ok()?),
            28,
        ),
        _ => (
            u64::from(u32_at(body, 12)?),
            u64::from(u32_at(body, 16)?),
            20,
        ),
    };
    let count = usize::from(u16_at(body, at + 2)?);
    at += 4;
    let mut offset = end.checked_add(first)?;
    let mut time = earliest;
    let shift = track.shift.saturating_mul(timescale) / u64::from(track.timescale);
    let mut segments = Vec::with_capacity(count);
    for _ in 0..count {
        let size = u64::from(u32_at(body, at)? & 0x7fff_ffff);
        let duration = u64::from(u32_at(body, at + 4)?);
        let next = offset.checked_add(size)?;
        segments.push(Segment {
            start: offset,
            end: next.checked_sub(1)?,
            time: Duration::from_nanos(
                (u128::from(time.saturating_sub(shift)) * 1_000_000_000 / u128::from(timescale))
                    as u64,
            ),
        });
        offset = next;
        time = time.saturating_add(duration);
        at += 12;
    }
    Some(segments)
}

/// The samples of one segment in decode order. `origin` is the byte the segment starts at in
/// the file, which an absolute data offset counts from.
pub fn samples(segment: &[u8], origin: u64, track: &Track) -> Result<Vec<Sample>> {
    let mut found = Vec::new();
    let mut runs_waiting = None;
    let mut at = 0usize;
    for (kind, body) in children(segment) {
        let size = u32_at(segment, at).unwrap_or(0) as usize;
        let header = match size {
            1 => 16,
            _ => 8,
        };
        let start = origin + at as u64;
        match &kind {
            b"moof" => runs_waiting = Some(runs(body, start, track)),
            b"mdat" => {
                let data_start = start + header as u64;
                for run in runs_waiting
                    .take()
                    .context("an mdat comes before its moof")?
                {
                    let from = run
                        .offset
                        .checked_sub(data_start)
                        .context("a sample starts before its mdat")?
                        as usize;
                    let data = body
                        .get(from..from + run.size as usize)
                        .context("a sample runs past its mdat")?;
                    found.push(Sample {
                        pts: run.pts,
                        keyframe: run.keyframe,
                        data: data.to_vec(),
                    });
                }
            }
            _ => {}
        }
        at += match size {
            1 => body.len() + 16,
            0 => segment.len() - at,
            _ => size,
        };
    }
    if found.is_empty() && runs_waiting.is_some() {
        bail!("the segment ends before its mdat");
    }
    Ok(found)
}

/// Where a sample sits in the file and when it plays.
struct Run {
    offset: u64,
    size: u32,
    pts: Duration,
    keyframe: bool,
}

/// The track from a `trak`, when it is an H.264 video track.
fn video_track(trak: &[u8], defaults: Defaults) -> Option<Track> {
    let tkhd = child(trak, b"tkhd")?;
    let id = match tkhd.first()? {
        1 => u32_at(tkhd, 20)?,
        _ => u32_at(tkhd, 12)?,
    };
    let mdia = child(trak, b"mdia")?;
    if child(mdia, b"hdlr")?.get(8..12)? != b"vide" {
        return None;
    }
    let mdhd = child(mdia, b"mdhd")?;
    let timescale = match mdhd.first()? {
        1 => u32_at(mdhd, 20)?,
        _ => u32_at(mdhd, 12)?,
    };
    let stsd = child(child(child(mdia, b"minf")?, b"stbl")?, b"stsd")?;
    let (kind, entry) = children(stsd.get(8..)?).next()?;
    if kind != *b"avc1" && kind != *b"avc3" {
        return None;
    }
    let width = u32::from(u16_at(entry, 24)?);
    let height = u32::from(u16_at(entry, 26)?);
    let avc = avc(child(entry.get(78..)?, b"avcC")?)?;
    let shift = child(trak, b"edts")
        .and_then(|edts| child(edts, b"elst"))
        .and_then(edit_shift)
        .unwrap_or(0);
    Some(Track {
        id,
        timescale: timescale.max(1),
        width,
        height,
        avc,
        shift,
        defaults,
    })
}

/// Reads an `avcC` record.
fn avc(record: &[u8]) -> Option<Avc> {
    let nal_length = usize::from(record.get(4)? & 3) + 1;
    let mut at = 6;
    let sets = |count: usize, at: &mut usize| -> Option<Vec<Vec<u8>>> {
        let mut sets = Vec::with_capacity(count);
        for _ in 0..count {
            let length = usize::from(u16_at(record, *at)?);
            sets.push(record.get(*at + 2..*at + 2 + length)?.to_vec());
            *at += 2 + length;
        }
        Some(sets)
    };
    let sps = sets(usize::from(record.get(5)? & 0x1f), &mut at)?;
    let count = usize::from(*record.get(at)?);
    at += 1;
    let pps = sets(count, &mut at)?;
    Some(Avc {
        record: record.to_vec(),
        nal_length,
        sps,
        pps,
    })
}

/// The media time the first edit starts at, which is the composition delay to take off.
fn edit_shift(elst: &[u8]) -> Option<u64> {
    let version = *elst.first()?;
    let count = u32_at(elst, 4)? as usize;
    let size = match version {
        1 => 20,
        _ => 12,
    };
    (0..count).find_map(|index| {
        let at = 8 + index * size;
        let time = match version {
            1 => i64::from_be_bytes(elst.get(at + 8..at + 16)?.try_into().ok()?),
            _ => i64::from(i32::from_be_bytes(
                elst.get(at + 4..at + 8)?.try_into().ok()?,
            )),
        };
        u64::try_from(time).ok()
    })
}

/// Every sample a `moof` lists for the track, with its byte in the file. `start` is the byte
/// the `moof` starts at.
fn runs(moof: &[u8], start: u64, track: &Track) -> Vec<Run> {
    let mut found = Vec::new();
    for (_, traf) in children(moof).filter(|(kind, _)| kind == b"traf") {
        let Some(tfhd) = child(traf, b"tfhd") else {
            continue;
        };
        let flags = u32_at(tfhd, 0).unwrap_or(0) & 0xff_ffff;
        if u32_at(tfhd, 4) != Some(track.id) {
            continue;
        }
        let mut at = 8;
        let mut field = |present: bool, wide: bool| -> Option<u64> {
            if !present {
                return None;
            }
            let value = match wide {
                true => u64::from_be_bytes(tfhd.get(at..at + 8)?.try_into().ok()?),
                false => u64::from(u32_at(tfhd, at)?),
            };
            at += if wide { 8 } else { 4 };
            Some(value)
        };
        let base = field(flags & 0x1 != 0, true).unwrap_or(start);
        field(flags & 0x2 != 0, false);
        let duration = field(flags & 0x8 != 0, false).map_or(track.defaults.duration, |v| v as u32);
        let size = field(flags & 0x10 != 0, false).map_or(track.defaults.size, |v| v as u32);
        let sample_flags =
            field(flags & 0x20 != 0, false).map_or(track.defaults.flags, |v| v as u32);
        let mut dts = child(traf, b"tfdt")
            .and_then(|tfdt| match tfdt.first()? {
                1 => Some(u64::from_be_bytes(tfdt.get(4..12)?.try_into().ok()?)),
                _ => u32_at(tfdt, 4).map(u64::from),
            })
            .unwrap_or(0);
        let mut offset = base;
        for (_, trun) in children(traf).filter(|(kind, _)| kind == b"trun") {
            let Some(runs) = trun_samples(
                trun,
                base,
                &mut offset,
                &mut dts,
                (duration, size, sample_flags),
                track,
            ) else {
                continue;
            };
            found.extend(runs);
        }
    }
    found
}

/// The samples of one `trun`. `offset` and `dts` carry on from the run before.
fn trun_samples(
    trun: &[u8],
    base: u64,
    offset: &mut u64,
    dts: &mut u64,
    (duration, size, sample_flags): (u32, u32, u32),
    track: &Track,
) -> Option<Vec<Run>> {
    let version = *trun.first()?;
    let flags = u32_at(trun, 0)? & 0xff_ffff;
    let count = u32_at(trun, 4)? as usize;
    let mut at = 8;
    if flags & 0x1 != 0 {
        let relative = i64::from(i32::from_be_bytes(trun.get(at..at + 4)?.try_into().ok()?));
        *offset = base.checked_add_signed(relative)?;
        at += 4;
    }
    let first_flags = match flags & 0x4 != 0 {
        true => {
            at += 4;
            Some(u32_at(trun, at - 4)?)
        }
        false => None,
    };
    // The count comes off the network: a run that lists fields per sample must hold them all.
    let room = match 4 * (flags & 0xf00).count_ones() as usize {
        0 => MAX_SAMPLES,
        per_sample => trun.len().saturating_sub(at) / per_sample,
    };
    if count > room {
        return None;
    }
    let mut runs = Vec::with_capacity(count);
    for index in 0..count {
        let mut next = |present: bool| -> Option<Option<u32>> {
            match present {
                true => {
                    at += 4;
                    Some(Some(u32_at(trun, at - 4)?))
                }
                false => Some(None),
            }
        };
        let this_duration = next(flags & 0x100 != 0)?.unwrap_or(duration);
        let this_size = next(flags & 0x200 != 0)?.unwrap_or(size);
        let this_flags = next(flags & 0x400 != 0)?
            .or_else(|| first_flags.filter(|_| index == 0))
            .unwrap_or(sample_flags);
        let composition = match next(flags & 0x800 != 0)? {
            Some(raw) if version == 1 => i64::from(raw as i32),
            Some(raw) => i64::from(raw),
            None => 0,
        };
        let shown = (*dts as i64)
            .saturating_add(composition)
            .saturating_sub(track.shift as i64)
            .max(0) as u64;
        runs.push(Run {
            offset: *offset,
            size: this_size,
            pts: Duration::from_nanos(
                (u128::from(shown) * 1_000_000_000 / u128::from(track.timescale)) as u64,
            ),
            keyframe: this_flags & 0x1_0000 == 0,
        });
        *offset = offset.checked_add(u64::from(this_size))?;
        *dts = dts.saturating_add(u64::from(this_duration));
    }
    Some(runs)
}

/// The child boxes of a box body, as type and body.
fn children(data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let size = u32_at(data, at)? as usize;
        let kind: [u8; 4] = data.get(at + 4..at + 8)?.try_into().ok()?;
        let (body, end) = match size {
            1 => {
                let large = u64::from_be_bytes(data.get(at + 8..at + 16)?.try_into().ok()?);
                let end = at.checked_add(usize::try_from(large).ok()?)?;
                (data.get(at + 16..end)?, end)
            }
            0 => (data.get(at + 8..)?, data.len()),
            size if size >= 8 => (data.get(at + 8..at + size)?, at + size),
            _ => return None,
        };
        at = end;
        Some((kind, body))
    })
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    children(data)
        .find(|(found, _)| found == kind)
        .map(|(_, body)| body)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two seconds of a 256x144 test pattern at 10 fps (hardware decoders refuse much smaller),
    /// H.264 Main with B-frames and GOPs of one second, written by ffmpeg as DASH fMP4 with a
    /// `sidx`.
    pub(crate) const TINY: &[u8] = include_bytes!("testdata/tiny-h264.mp4");

    #[test]
    fn the_head_names_the_h264_track() {
        let track = Track::read(TINY).unwrap();
        assert_eq!((track.width, track.height), (256, 144));
        assert_eq!(track.avc.nal_length, 4);
        assert_eq!((track.avc.sps.len(), track.avc.pps.len()), (1, 1));
    }

    #[test]
    fn every_segment_gives_its_samples_with_their_times() {
        let track = Track::read(TINY).unwrap();
        let segments = index(TINY, &track);
        assert_eq!(segments.len(), 2);
        // ffmpeg's sidx may or may not count the two frames the B-frames delay the first picture
        assert!(segments[0].time <= Duration::from_millis(200));
        assert_eq!(segments[1].time - segments[0].time, Duration::from_secs(1));
        let mut samples = Vec::new();
        for segment in &segments {
            let bytes = &TINY[segment.start as usize..=segment.end as usize];
            samples.extend(super::samples(bytes, segment.start, &track).unwrap());
        }
        assert_eq!(samples.len(), 20);
        assert!(samples[0].keyframe && samples[10].keyframe);
        assert!(!samples[1].keyframe);
        let mut shown: Vec<_> = samples.iter().map(|sample| sample.pts).collect();
        shown.sort();
        assert_eq!(shown[0], Duration::from_millis(200));
        assert_eq!(shown[19], Duration::from_millis(2100));
    }

    #[test]
    fn a_trun_with_a_huge_count_gives_up_without_allocating() {
        let track = Track::read(TINY).unwrap();
        for flags in [0x00, 0x02] {
            let trun = [0, 0, flags, 0, 0xff, 0xff, 0xff, 0xff];
            let runs = trun_samples(&trun, 0, &mut 0, &mut 0, (1, 1, 0), &track);
            assert!(runs.is_none());
        }
    }
}
