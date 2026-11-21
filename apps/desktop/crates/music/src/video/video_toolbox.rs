//! The macOS video decoder: a VideoToolbox decompression session, decoding on the media engine
//! and handing out NV12 (`420v`) pixel buffers, read back for the converter.
//!
//! UNTESTED: written and reviewed on Windows, never compiled or run on a Mac. It mirrors the
//! Media Foundation backend, so check it against the same fixture test first
//! (`cargo test -p music video::`).
//!
//! VideoToolbox hands pictures back in decode order, so a few are held and handed on by
//! presentation time, which is what a B-frame stream needs.

use std::ffi::c_void;
use std::ptr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Result, bail};

use super::{Emit, Nv12, Sample, Track, VideoDecoder};

/// How many decoded pictures are held for reordering: more than the B-frames of any YouTube
/// stream run ahead.
const REORDER: usize = 4;
/// `kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange`, NV12 at limited range.
const NV12: i32 = 0x3432_3076;
/// `kCMTimeFlags_Valid`.
const VALID: u32 = 1;
/// The timescale samples are timed in, in units a second.
const SCALE: i32 = 1_000_000;

type OsStatus = i32;
type CfRef = *const c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct CmTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

#[repr(C)]
struct CmSampleTimingInfo {
    duration: CmTime,
    presentation: CmTime,
    decode: CmTime,
}

type OutputCallback = extern "C" fn(
    refcon: *mut c_void,
    frame_refcon: *mut c_void,
    status: OsStatus,
    flags: u32,
    image: CfRef,
    pts: CmTime,
    duration: CmTime,
);

#[repr(C)]
struct OutputCallbackRecord {
    callback: OutputCallback,
    refcon: *mut c_void,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFAllocatorNull: CfRef;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFRelease(object: CfRef);
    fn CFNumberCreate(allocator: CfRef, kind: isize, value: *const c_void) -> CfRef;
    fn CFDictionaryCreate(
        allocator: CfRef,
        keys: *const CfRef,
        values: *const CfRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CfRef;
}

#[link(name = "CoreMedia", kind = "framework")]
unsafe extern "C" {
    fn CMVideoFormatDescriptionCreateFromH264ParameterSets(
        allocator: CfRef,
        count: usize,
        sets: *const *const u8,
        sizes: *const usize,
        nal_header_length: i32,
        out: *mut CfRef,
    ) -> OsStatus;
    fn CMBlockBufferCreateWithMemoryBlock(
        allocator: CfRef,
        memory: *mut c_void,
        length: usize,
        block_allocator: CfRef,
        custom: *const c_void,
        offset: usize,
        data_length: usize,
        flags: u32,
        out: *mut CfRef,
    ) -> OsStatus;
    fn CMSampleBufferCreateReady(
        allocator: CfRef,
        data: CfRef,
        format: CfRef,
        samples: isize,
        timings: isize,
        timing: *const CmSampleTimingInfo,
        sizes_count: isize,
        sizes: *const usize,
        out: *mut CfRef,
    ) -> OsStatus;
}

#[link(name = "CoreVideo", kind = "framework")]
unsafe extern "C" {
    static kCVPixelBufferPixelFormatTypeKey: CfRef;
    fn CVPixelBufferLockBaseAddress(buffer: CfRef, flags: u64) -> i32;
    fn CVPixelBufferUnlockBaseAddress(buffer: CfRef, flags: u64) -> i32;
    fn CVPixelBufferGetBaseAddressOfPlane(buffer: CfRef, plane: usize) -> *const u8;
    fn CVPixelBufferGetBytesPerRowOfPlane(buffer: CfRef, plane: usize) -> usize;
    fn CVPixelBufferGetHeightOfPlane(buffer: CfRef, plane: usize) -> usize;
    fn CVPixelBufferGetWidth(buffer: CfRef) -> usize;
    fn CVPixelBufferGetHeight(buffer: CfRef) -> usize;
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTDecompressionSessionCreate(
        allocator: CfRef,
        format: CfRef,
        decoder_specification: CfRef,
        image_attributes: CfRef,
        callback: *const OutputCallbackRecord,
        out: *mut CfRef,
    ) -> OsStatus;
    fn VTDecompressionSessionDecodeFrame(
        session: CfRef,
        sample: CfRef,
        flags: u32,
        frame_refcon: *mut c_void,
        info: *mut u32,
    ) -> OsStatus;
    fn VTDecompressionSessionWaitForAsynchronousFrames(session: CfRef) -> OsStatus;
    fn VTDecompressionSessionInvalidate(session: CfRef);
}

/// A picture copied out of its pixel buffer, waiting for its turn.
struct Held {
    pts: Duration,
    width: u32,
    height: u32,
    y: Vec<u8>,
    y_stride: usize,
    uv: Vec<u8>,
    uv_stride: usize,
}

/// The decompression session and the pictures waiting to be handed on in order.
pub struct Decoder {
    session: CfRef,
    format: CfRef,
    held: Arc<Mutex<Vec<Held>>>,
    /// The `refcon` the callback reads, a leaked clone of `held` freed on drop.
    refcon: *const Mutex<Vec<Held>>,
}

impl Decoder {
    pub fn new(track: &Track) -> Result<Self> {
        let sets: Vec<&Vec<u8>> = track.avc.sps.iter().chain(&track.avc.pps).collect();
        let pointers: Vec<*const u8> = sets.iter().map(|set| set.as_ptr()).collect();
        let sizes: Vec<usize> = sets.iter().map(|set| set.len()).collect();
        let held = Arc::new(Mutex::new(Vec::new()));
        let refcon = Arc::into_raw(held.clone());
        unsafe {
            let mut format = ptr::null();
            let status = CMVideoFormatDescriptionCreateFromH264ParameterSets(
                ptr::null(),
                pointers.len(),
                pointers.as_ptr(),
                sizes.as_ptr(),
                track.avc.nal_length as i32,
                &mut format,
            );
            if status != 0 {
                drop(Arc::from_raw(refcon));
                bail!("videotoolbox refuses the h.264 parameter sets ({status})");
            }
            let pixel_format = CFNumberCreate(ptr::null(), 3, (&NV12 as *const i32).cast());
            let keys = [kCVPixelBufferPixelFormatTypeKey];
            let values = [pixel_format];
            let attributes = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            CFRelease(pixel_format);
            let record = OutputCallbackRecord {
                callback: decoded,
                refcon: refcon as *mut c_void,
            };
            let mut session = ptr::null();
            let status = VTDecompressionSessionCreate(
                ptr::null(),
                format,
                ptr::null(),
                attributes,
                &record,
                &mut session,
            );
            CFRelease(attributes);
            if status != 0 {
                CFRelease(format);
                drop(Arc::from_raw(refcon));
                bail!("cannot open a videotoolbox session ({status})");
            }
            Ok(Self {
                session,
                format,
                held,
                refcon,
            })
        }
    }

    /// Hands on held pictures in presentation order until at most `keep` are left.
    fn release(&self, keep: usize, emit: &mut Emit<'_>) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        held.sort_by_key(|picture| std::cmp::Reverse(picture.pts));
        while held.len() > keep {
            let Some(picture) = held.pop() else { break };
            emit(Nv12 {
                pts: picture.pts,
                width: picture.width,
                height: picture.height,
                y: &picture.y,
                y_stride: picture.y_stride,
                uv: &picture.uv,
                uv_stride: picture.uv_stride,
            });
        }
    }
}

impl VideoDecoder for Decoder {
    fn name(&self) -> String {
        "videotoolbox".into()
    }

    fn decode(&mut self, sample: &Sample, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            let mut block = ptr::null();
            let status = CMBlockBufferCreateWithMemoryBlock(
                ptr::null(),
                sample.data.as_ptr() as *mut c_void,
                sample.data.len(),
                kCFAllocatorNull,
                ptr::null(),
                0,
                sample.data.len(),
                0,
                &mut block,
            );
            if status != 0 {
                bail!("cannot wrap a video sample ({status})");
            }
            let time = CmTime {
                value: sample.pts.as_micros() as i64,
                timescale: SCALE,
                flags: VALID,
                epoch: 0,
            };
            let invalid = CmTime {
                value: 0,
                timescale: 0,
                flags: 0,
                epoch: 0,
            };
            let timing = CmSampleTimingInfo {
                duration: invalid,
                presentation: time,
                decode: invalid,
            };
            let size = sample.data.len();
            let mut buffer = ptr::null();
            let status = CMSampleBufferCreateReady(
                ptr::null(),
                block,
                self.format,
                1,
                1,
                &timing,
                1,
                &size,
                &mut buffer,
            );
            CFRelease(block);
            if status != 0 {
                bail!("cannot make a video sample buffer ({status})");
            }
            // Synchronous: the callback has run by the time this returns, so the sample's bytes
            // may go.
            let status = VTDecompressionSessionDecodeFrame(
                self.session,
                buffer,
                0,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            CFRelease(buffer);
            if status != 0 {
                bail!("videotoolbox failed a picture ({status})");
            }
        }
        self.release(REORDER, emit);
        Ok(())
    }

    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            VTDecompressionSessionWaitForAsynchronousFrames(self.session);
        }
        self.release(0, emit);
        Ok(())
    }

    fn reset(&mut self) -> Result<()> {
        unsafe {
            VTDecompressionSessionWaitForAsynchronousFrames(self.session);
        }
        self.held
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        Ok(())
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        unsafe {
            VTDecompressionSessionInvalidate(self.session);
            CFRelease(self.session);
            CFRelease(self.format);
            drop(Arc::from_raw(self.refcon));
        }
    }
}

/// Where VideoToolbox hands each picture: copied out of its pixel buffer into the held list.
extern "C" fn decoded(
    refcon: *mut c_void,
    _frame_refcon: *mut c_void,
    status: OsStatus,
    _flags: u32,
    image: CfRef,
    pts: CmTime,
    _duration: CmTime,
) {
    if status != 0 || image.is_null() || refcon.is_null() {
        return;
    }
    let held = unsafe { &*(refcon as *const Mutex<Vec<Held>>) };
    let pts = match pts.flags & VALID != 0 && pts.timescale > 0 {
        true => Duration::from_nanos(
            (i128::from(pts.value.max(0)) * 1_000_000_000 / i128::from(pts.timescale)) as u64,
        ),
        false => Duration::ZERO,
    };
    unsafe {
        if CVPixelBufferLockBaseAddress(image, 1) != 0 {
            return;
        }
        let plane = |index: usize| {
            let stride = CVPixelBufferGetBytesPerRowOfPlane(image, index);
            let rows = CVPixelBufferGetHeightOfPlane(image, index);
            let base = CVPixelBufferGetBaseAddressOfPlane(image, index);
            let bytes = match base.is_null() {
                true => Vec::new(),
                false => std::slice::from_raw_parts(base, stride * rows).to_vec(),
            };
            (bytes, stride)
        };
        let (y, y_stride) = plane(0);
        let (uv, uv_stride) = plane(1);
        let width = CVPixelBufferGetWidth(image) as u32;
        let height = CVPixelBufferGetHeight(image) as u32;
        CVPixelBufferUnlockBaseAddress(image, 1);
        if y.is_empty() || uv.is_empty() {
            return;
        }
        held.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Held {
                pts,
                width,
                height,
                y,
                y_stride,
                uv,
                uv_stride,
            });
    }
}
