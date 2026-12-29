//! The Linux video decoder: FFmpeg's H.264 decoder from the system's libavcodec, in software
//! over a few threads. It hands out planar 4:2:0, whose chroma planes are interleaved into the
//! NV12 the converter reads.
//!
//! FFmpeg reads the `avcC` record and the length-prefixed samples as the file holds them, and
//! hands pictures back in presentation order, so neither Annex B nor reordering is needed here.

use std::ffi::{CStr, c_char};
use std::num::NonZero;
use std::ptr;
use std::sync::Once;
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use ffmpeg_sys_next as ff;

use super::{Emit, Nv12, Sample, Track, VideoDecoder};

/// The timebase samples are handed over in, microseconds.
const MICROS: ff::AVRational = ff::AVRational {
    num: 1,
    den: 1_000_000,
};
/// The most threads a picture is decoded over. Each frame thread holds a picture back, so more
/// of them only delay the first one.
const THREADS: usize = 8;

/// The H.264 decoder and the packet and frame it is fed and read through.
pub struct Decoder {
    context: *mut ff::AVCodecContext,
    packet: *mut ff::AVPacket,
    frame: *mut ff::AVFrame,
    /// The chroma of the picture being handed out, interleaved, kept for its allocation.
    uv: Vec<u8>,
    threads: usize,
}

impl Decoder {
    pub fn new(track: &Track) -> Result<Self> {
        static QUIET: Once = Once::new();
        // FFmpeg logs to stderr by default; what matters reaches the log through the errors.
        QUIET.call_once(|| unsafe { ff::av_log_set_level(ff::AV_LOG_FATAL) });
        let threads = thread::available_parallelism()
            .map_or(1, NonZero::get)
            .min(THREADS);
        unsafe {
            let codec = ff::avcodec_find_decoder(ff::AVCodecID::AV_CODEC_ID_H264);
            if codec.is_null() {
                bail!("this libavcodec has no h.264 decoder");
            }
            // Dropping it frees whatever was allocated, so every early return below is clean.
            let decoder = Self {
                context: ff::avcodec_alloc_context3(codec),
                packet: ff::av_packet_alloc(),
                frame: ff::av_frame_alloc(),
                uv: Vec::new(),
                threads,
            };
            if decoder.context.is_null() || decoder.packet.is_null() || decoder.frame.is_null() {
                bail!("cannot allocate the h.264 decoder");
            }
            let record = &track.avc.record;
            // FFmpeg frees the extradata with the context and reads past its end, so it is
            // FFmpeg's own allocation, padded.
            let extradata =
                ff::av_mallocz(record.len() + ff::AV_INPUT_BUFFER_PADDING_SIZE as usize)
                    .cast::<u8>();
            if extradata.is_null() {
                bail!("cannot allocate the h.264 parameter sets");
            }
            ptr::copy_nonoverlapping(record.as_ptr(), extradata, record.len());
            let context = &mut *decoder.context;
            context.extradata = extradata;
            context.extradata_size = record.len() as i32;
            context.width = track.width as i32;
            context.height = track.height as i32;
            context.pkt_timebase = MICROS;
            context.thread_count = threads as i32;
            context.thread_type = ff::FF_THREAD_FRAME | ff::FF_THREAD_SLICE;
            check(
                ff::avcodec_open2(decoder.context, codec, ptr::null_mut()),
                "the decoder refuses the h.264 stream",
            )?;
            Ok(decoder)
        }
    }

    /// Takes every picture the decoder has ready.
    unsafe fn drain(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            loop {
                let status = ff::avcodec_receive_frame(self.context, self.frame);
                if status == ff::AVERROR(libc::EAGAIN) || status == ff::AVERROR_EOF {
                    return Ok(());
                }
                check(status, "the decoder failed a picture")?;
                let shown = self.picture(emit);
                ff::av_frame_unref(self.frame);
                shown?;
            }
        }
    }

    /// Hands the decoded frame to `emit` as NV12.
    unsafe fn picture(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        let frame = unsafe { &*self.frame };
        let at = match frame.best_effort_timestamp {
            ff::AV_NOPTS_VALUE => frame.pts,
            at => at,
        };
        let pts = Duration::from_micros(at.max(0) as u64);
        if frame.width <= 0 || frame.height <= 0 {
            bail!("the decoder handed out an empty picture");
        }
        let (width, height) = (frame.width as usize, frame.height as usize);
        let half = (width.div_ceil(2), height.div_ceil(2));
        let (y, y_stride) = unsafe { plane(frame, 0, (width, height))? };
        let (uv, uv_stride) = match frame.format {
            format if format == ff::AVPixelFormat::AV_PIX_FMT_NV12 as i32 => unsafe {
                plane(frame, 1, (half.0 * 2, half.1))?
            },
            format
                if format == ff::AVPixelFormat::AV_PIX_FMT_YUV420P as i32
                    || format == ff::AVPixelFormat::AV_PIX_FMT_YUVJ420P as i32 =>
            {
                let (u, u_stride) = unsafe { plane(frame, 1, half)? };
                let (v, v_stride) = unsafe { plane(frame, 2, half)? };
                interleave((u, u_stride), (v, v_stride), half, &mut self.uv);
                (&self.uv[..], half.0 * 2)
            }
            format => bail!("the decoder handed out pixel format {format}, not 8-bit 4:2:0"),
        };
        emit(Nv12 {
            pts,
            width: width as u32,
            height: height as u32,
            y,
            y_stride,
            uv,
            uv_stride,
        });
        Ok(())
    }
}

impl VideoDecoder for Decoder {
    fn name(&self) -> String {
        let version = unsafe { ff::avcodec_version() };
        format!(
            "ffmpeg libavcodec {}.{} (software, {} threads)",
            version >> 16,
            (version >> 8) & 0xff,
            self.threads
        )
    }

    fn decode(&mut self, sample: &Sample, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            ff::av_packet_unref(self.packet);
            // A buffer of FFmpeg's own, padded as the decoder reads past the end.
            check(
                ff::av_new_packet(self.packet, sample.data.len() as i32),
                "cannot allocate a video packet",
            )?;
            let packet = &mut *self.packet;
            ptr::copy_nonoverlapping(sample.data.as_ptr(), packet.data, sample.data.len());
            packet.pts = sample.pts.as_micros() as i64;
            if sample.keyframe {
                packet.flags |= ff::AV_PKT_FLAG_KEY;
            }
            loop {
                let status = ff::avcodec_send_packet(self.context, self.packet);
                if status == ff::AVERROR(libc::EAGAIN) {
                    self.drain(emit)?;
                    continue;
                }
                ff::av_packet_unref(self.packet);
                check(status, "the decoder refused a sample")?;
                break;
            }
            self.drain(emit)
        }
    }

    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            let status = ff::avcodec_send_packet(self.context, ptr::null());
            if status != ff::AVERROR_EOF {
                check(status, "the decoder would not drain")?;
            }
            self.drain(emit)
        }
    }

    fn reset(&mut self) -> Result<()> {
        unsafe {
            ff::av_packet_unref(self.packet);
            ff::avcodec_flush_buffers(self.context);
        }
        Ok(())
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.packet);
            ff::avcodec_free_context(&mut self.context);
        }
    }
}

/// Fails with FFmpeg's words for a negative `status`.
fn check(status: i32, what: &str) -> Result<()> {
    if status >= 0 {
        return Ok(());
    }
    let mut words = [0 as c_char; 128];
    unsafe {
        ff::av_strerror(status, words.as_mut_ptr(), words.len());
        bail!(
            "{what}: {}",
            CStr::from_ptr(words.as_ptr()).to_string_lossy()
        )
    }
}

/// Plane `index` of `frame` and its stride, as far as `size` (bytes a row, rows) of it reaches.
unsafe fn plane(frame: &ff::AVFrame, index: usize, size: (usize, usize)) -> Result<(&[u8], usize)> {
    let (row, rows) = size;
    let stride = usize::try_from(frame.linesize[index]).unwrap_or(0);
    if frame.data[index].is_null() || stride < row || rows == 0 {
        bail!("the decoder handed out a picture without plane {index}");
    }
    let length = stride * (rows - 1) + row;
    Ok((
        unsafe { std::slice::from_raw_parts(frame.data[index], length) },
        stride,
    ))
}

/// Lays planar chroma out as NV12 does, `u` and `v` (each a plane and its stride) alternating
/// along each of `size` (columns, rows) into `out`.
fn interleave(u: (&[u8], usize), v: (&[u8], usize), size: (usize, usize), out: &mut Vec<u8>) {
    let (columns, rows) = size;
    out.clear();
    out.reserve(columns * rows * 2);
    for row in 0..rows {
        let u = &u.0[row * u.1..][..columns];
        let v = &v.0[row * v.1..][..columns];
        out.extend(u.iter().zip(v).flat_map(|(&u, &v)| [u, v]));
    }
}

#[cfg(test)]
mod tests {
    use super::super::mp4::{self, Track};
    use super::*;

    #[test]
    fn the_test_pattern_decodes_to_every_picture() {
        let tiny = include_bytes!("testdata/tiny-h264.mp4");
        let track = Track::read(tiny).unwrap();
        let mut decoder = Decoder::new(&track).unwrap();
        let mut shown = Vec::new();
        let mut emit = |picture: Nv12<'_>| {
            assert_eq!((picture.width, picture.height), (256, 144));
            assert!(picture.uv.len() >= picture.uv_stride * 71 + 256);
            shown.push(picture.pts);
        };
        for segment in mp4::index(tiny, &track) {
            let bytes = &tiny[segment.start as usize..=segment.end as usize];
            for sample in mp4::samples(bytes, segment.start, &track).unwrap() {
                decoder.decode(&sample, &mut emit).unwrap();
            }
        }
        decoder.flush(&mut emit).unwrap();
        assert_eq!(shown.len(), 20, "decoded with {}", decoder.name());
        assert!(shown.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn planar_chroma_alternates_row_by_row_skipping_the_padding() {
        let u = [1, 2, 0, 3, 4, 0];
        let v = [5, 6, 0, 0, 7, 8, 0, 0];
        let mut out = Vec::new();
        interleave((&u, 3), (&v, 4), (2, 2), &mut out);
        assert_eq!(out, [1, 5, 2, 6, 3, 7, 4, 8]);
    }
}
