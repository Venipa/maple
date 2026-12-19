//! The Windows video decoder: Media Foundation's H.264 decoder MFT, driven synchronously. It
//! decodes on the GPU through a D3D11 device when the driver offers one and in software
//! otherwise, and hands out NV12 either way, read back to system memory for the converter.

use std::mem::ManuallyDrop;
use std::sync::Once;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0,
    D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_CREATE_DEVICE_VIDEO_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice, ID3D11Device,
    ID3D11Multithread,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::Interface as _;

use super::{Emit, Nv12, Sample, Track, VideoDecoder, annex_b};

/// The H.264 decoder MFT and what it was set up with.
pub struct Decoder {
    transform: IMFTransform,
    avc: super::Avc,
    /// Keeps the device the MFT decodes on alive. `None` in software.
    _manager: Option<IMFDXGIDeviceManager>,
    hardware: bool,
    /// Whether the MFT allocates its own output samples, as it does on the GPU.
    provides: bool,
    output_size: u32,
    /// The picture as shown, and the frame the decoder lays it out in, which is padded to whole
    /// macroblocks (1088 lines for 1080p).
    width: u32,
    height: u32,
    coded_height: u32,
    stride: usize,
    /// Pictures before this are not shown, so they stay on the GPU.
    skip_to: Duration,
}

impl Decoder {
    /// Opens the decoder for `track` on the calling thread, which it must then stay on.
    pub fn new(track: &Track) -> Result<Self> {
        static STARTED: Once = Once::new();
        unsafe {
            // A thread already in a COM apartment keeps it; MF works from either.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            STARTED.call_once(|| {
                if let Err(error) = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET) {
                    log::warn!("video: media foundation did not start: {error}");
                }
            });
            let transform: IMFTransform =
                CoCreateInstance(&CLSID_MSH264DecoderMFT, None, CLSCTX_INPROC_SERVER)
                    .context("cannot create the h.264 decoder")?;
            // Output as soon as the reordering allows, not once the level's whole picture buffer
            // has filled, which for a small picture is a second or more of delay.
            let _ = transform.GetAttributes()?.SetUINT32(&MF_LOW_LATENCY, 1);
            let manager = match std::env::var_os("MAPLE_VIDEO_SOFTWARE") {
                Some(_) => Err(anyhow::anyhow!("MAPLE_VIDEO_SOFTWARE is set")),
                None => gpu(&transform),
            }
            .inspect_err(|error| log::debug!("video: decoding in software: {error:#}"))
            .ok();
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            input.SetUINT64(
                &MF_MT_FRAME_SIZE,
                (u64::from(track.width) << 32) | u64::from(track.height),
            )?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            transform
                .SetInputType(0, &input, 0)
                .context("the decoder refuses the h.264 stream")?;
            let mut decoder = Self {
                transform,
                avc: track.avc.clone(),
                hardware: manager.is_some(),
                _manager: manager,
                provides: false,
                output_size: 0,
                width: track.width,
                height: track.height,
                coded_height: track.height,
                stride: track.width as usize,
                skip_to: Duration::ZERO,
            };
            decoder.choose_output()?;
            decoder
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            decoder
                .transform
                .ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(decoder)
        }
    }

    /// Sets the NV12 output type and reads the layout it comes in. Called again when the
    /// decoder reports a format change, which it does once it has parsed the first SPS.
    unsafe fn choose_output(&mut self) -> Result<()> {
        unsafe {
            let mut index = 0;
            let chosen = loop {
                let offered = self
                    .transform
                    .GetOutputAvailableType(0, index)
                    .context("the decoder offers no nv12 output")?;
                if offered.GetGUID(&MF_MT_SUBTYPE)? == MFVideoFormat_NV12 {
                    break offered;
                }
                index += 1;
            };
            self.transform.SetOutputType(0, &chosen, 0)?;
            if let Ok(size) = chosen.GetUINT64(&MF_MT_FRAME_SIZE) {
                self.coded_height = (size as u32).max(self.height);
                self.stride = ((size >> 32) as usize).max(self.width as usize);
            }
            if let Ok(stride) = chosen.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
                self.stride = (stride as i32).unsigned_abs() as usize;
            }
            let info = self.transform.GetOutputStreamInfo(0)?;
            self.provides = info.dwFlags
                & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0)
                    as u32
                != 0;
            self.output_size = info.cbSize;
            Ok(())
        }
    }

    /// Takes every picture the decoder has ready.
    unsafe fn drain(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            loop {
                let sample = match self.provides {
                    true => None,
                    false => {
                        let sample = MFCreateSample()?;
                        sample.AddBuffer(&MFCreateMemoryBuffer(self.output_size)?)?;
                        Some(sample)
                    }
                };
                let mut buffers = [MFT_OUTPUT_DATA_BUFFER {
                    dwStreamID: 0,
                    pSample: ManuallyDrop::new(sample),
                    dwStatus: 0,
                    pEvents: ManuallyDrop::new(None),
                }];
                let mut status = 0;
                let result = self.transform.ProcessOutput(0, &mut buffers, &mut status);
                let [mut buffer] = buffers;
                let sample = ManuallyDrop::take(&mut buffer.pSample);
                drop(ManuallyDrop::take(&mut buffer.pEvents));
                match result {
                    Ok(()) => {
                        if let Some(sample) = sample {
                            self.picture(&sample, emit)?;
                        }
                    }
                    Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                    Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                        self.choose_output()?
                    }
                    Err(error) => return Err(error).context("the decoder failed a picture"),
                }
            }
        }
    }

    /// Hands one decoded sample to `emit` as NV12, locked for as long as it reads.
    unsafe fn picture(&self, sample: &IMFSample, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            let pts = Duration::from_nanos(sample.GetSampleTime().unwrap_or(0).max(0) as u64 * 100);
            // Reading a picture back waits on the GPU and takes most of the decoder's time.
            if pts < self.skip_to {
                emit(Nv12 {
                    pts,
                    width: self.width,
                    height: self.height,
                    y: &[],
                    y_stride: 0,
                    uv: &[],
                    uv_stride: 0,
                });
                return Ok(());
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut stride = self.stride;
            let (data, unlock): (*mut u8, Box<dyn Fn()>) = match buffer.cast::<IMF2DBuffer>() {
                Ok(planar) => {
                    let mut scan0 = std::ptr::null_mut();
                    let mut pitch = 0;
                    planar.Lock2D(&mut scan0, &mut pitch)?;
                    stride = pitch.unsigned_abs() as usize;
                    (
                        scan0,
                        Box::new(move || {
                            let _ = planar.Unlock2D();
                        }),
                    )
                }
                Err(_) => {
                    let mut start = std::ptr::null_mut();
                    buffer.Lock(&mut start, None, None)?;
                    (
                        start,
                        Box::new(move || {
                            let _ = buffer.Unlock();
                        }),
                    )
                }
            };
            if data.is_null() {
                unlock();
                bail!("the decoder handed out an empty picture");
            }
            let luma = stride * self.coded_height as usize;
            let planes = std::slice::from_raw_parts(data, luma + luma / 2);
            emit(Nv12 {
                pts,
                width: self.width,
                height: self.height,
                y: &planes[..luma],
                y_stride: stride,
                uv: &planes[luma..],
                uv_stride: stride,
            });
            unlock();
            Ok(())
        }
    }
}

impl VideoDecoder for Decoder {
    fn name(&self) -> String {
        match self.hardware {
            true => "media foundation (d3d11 hardware)".into(),
            false => "media foundation (software)".into(),
        }
    }

    fn decode(&mut self, sample: &Sample, emit: &mut Emit<'_>) -> Result<()> {
        let data = annex_b(&self.avc, sample);
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
            let mut start = std::ptr::null_mut();
            buffer.Lock(&mut start, None, None)?;
            std::ptr::copy_nonoverlapping(data.as_ptr(), start, data.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(data.len() as u32)?;
            let input = MFCreateSample()?;
            input.AddBuffer(&buffer)?;
            input.SetSampleTime((sample.pts.as_nanos() / 100) as i64)?;
            if sample.keyframe {
                input.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
            }
            loop {
                match self.transform.ProcessInput(0, &input, 0) {
                    Ok(()) => break,
                    Err(error) if error.code() == MF_E_NOTACCEPTING => self.drain(emit)?,
                    Err(error) => return Err(error).context("the decoder refused a sample"),
                }
            }
            self.drain(emit)
        }
    }

    fn skip_to(&mut self, at: Duration) {
        self.skip_to = at;
    }

    fn flush(&mut self, emit: &mut Emit<'_>) -> Result<()> {
        unsafe {
            self.transform
                .ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0)?;
            self.drain(emit)
        }
    }

    fn reset(&mut self) -> Result<()> {
        unsafe {
            Ok(self
                .transform
                .ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0)?)
        }
    }
}

/// Hands the decoder a D3D11 device to decode on, when it takes one.
unsafe fn gpu(transform: &IMFTransform) -> Result<IMFDXGIDeviceManager> {
    unsafe {
        if transform
            .GetAttributes()?
            .GetUINT32(&MF_SA_D3D11_AWARE)
            .unwrap_or(0)
            == 0
        {
            bail!("the decoder is not d3d11 aware");
        }
        let mut device: Option<ID3D11Device> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&[
                D3D_FEATURE_LEVEL_11_1,
                D3D_FEATURE_LEVEL_11_0,
                D3D_FEATURE_LEVEL_10_0,
            ]),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .context("no d3d11 video device")?;
        let device = device.context("no d3d11 video device")?;
        let _ = device
            .cast::<ID3D11Multithread>()?
            .SetMultithreadProtected(true);
        let mut token = 0;
        let mut manager = None;
        MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
        let manager = manager.context("no dxgi device manager")?;
        manager.ResetDevice(&device, token)?;
        transform
            .ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)
            .context("the decoder refuses the d3d11 device")?;
        Ok(manager)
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
}
