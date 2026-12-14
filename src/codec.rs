//! VideoToolbox emits compressed, non-reordered pictures on a serial timeline.
//! Hold only the last access unit until we know exactly how long it was visible.
use anyhow::{Context, Result, anyhow, ensure};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_av_foundation::*;
use objc2_avf_audio::*;
use objc2_core_audio_types::*;
use objc2_core_foundation::*;
use objc2_core_media::*;
use objc2_core_video::*;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use objc2_video_toolbox::*;
use std::{
    path::Path,
    ptr::{NonNull, null, null_mut},
    time::{Duration, Instant},
};

use crate::focus::{Focus, Pointer};
use crate::ink::Ink;

fn check(status: i32, what: &str) -> Result<()> {
    ensure!(status == 0, "{what} failed ({status})");
    Ok(())
}

// All callers pass the out-parameter of a successful Apple Create function.
unsafe fn owned<T: Type>(p: *mut T) -> Result<CFRetained<T>> {
    Ok(unsafe { CFRetained::from_raw(NonNull::new(p).context("No media object")?) })
}
fn time(ns: u64) -> CMTime {
    unsafe { CMTime::new(ns as i64, 1_000_000_000) }
}

struct Mux {
    file: Retained<AVAssetWriter>,
    video: Retained<AVAssetWriterInput>,
    audio: Retained<AVAssetWriterInput>,
    format: CFRetained<CMFormatDescription>,
    audio_count: u64,
    /// The AAC encoder works on 1024-sample frames. Handing it whole frames
    /// instead of each small microphone packet saves most of its wakeups.
    queued: Vec<i16>,
}

impl Mux {
    fn new(path: &Path, first: &CMSampleBuffer) -> Result<Self> {
        unsafe {
            let file = AVAssetWriter::assetWriterWithURL_fileType_error(
                &*NSURL::from_file_path(path).context("Invalid movie URL")?,
                AVFileTypeMPEG4.unwrap(),
            )
            .map_err(|e| anyhow!("{e}"))?;
            let hint = first
                .format_description()
                .context("No compressed video format")?;
            let video =
                AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
                    AVMediaTypeVideo.unwrap(),
                    None,
                    Some(&hint),
                );
            let mut desc = AudioStreamBasicDescription {
                mSampleRate: 16000.,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kAudioFormatFlagIsSignedInteger | kAudioFormatFlagIsPacked,
                mBytesPerPacket: 2,
                mFramesPerPacket: 1,
                mBytesPerFrame: 2,
                mChannelsPerFrame: 1,
                mBitsPerChannel: 16,
                mReserved: 0,
            };
            let mut out = null();
            check(
                CMAudioFormatDescriptionCreate(
                    None,
                    NonNull::from(&mut desc),
                    0,
                    null(),
                    0,
                    null(),
                    None,
                    NonNull::from(&mut out),
                ),
                "PCM format",
            )?;
            let format = owned(out.cast_mut())?;
            let opts = NSDictionary::<NSString, AnyObject>::from_slices(
                &[
                    AVFormatIDKey.unwrap(),
                    AVSampleRateKey.unwrap(),
                    AVNumberOfChannelsKey.unwrap(),
                    AVEncoderBitRateKey.unwrap(),
                ],
                &[
                    &*NSNumber::new_u32(kAudioFormatMPEG4AAC),
                    &*NSNumber::new_i32(16000),
                    &*NSNumber::new_i32(1),
                    &*NSNumber::new_i32(24000),
                ],
            );
            let audio =
                AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings_sourceFormatHint(
                    AVMediaTypeAudio.unwrap(),
                    Some(&opts),
                    Some(&format),
                );
            for input in [&video, &audio] {
                input.setExpectsMediaDataInRealTime(true);
                ensure!(file.canAddInput(input), "Incompatible MP4 track");
                file.addInput(input);
            }
            // Common multiple of the video and audio timebases. The default
            // movie clock can round a sub-millisecond final edit down.
            file.setMovieTimeScale(240_000);
            video.setMediaTimeScale(60_000);
            // Fragments keep an interrupted recording playable up to the last
            // two seconds. Finishing still writes one ordinary, compact movie.
            file.setMovieFragmentInterval(CMTime::new(2, 1));
            ensure!(file.startWriting(), "MP4 start failed: {:?}", file.error());
            file.startSessionAtSourceTime(time(0));
            Ok(Self {
                file,
                video,
                audio,
                format,
                audio_count: 0,
                queued: Vec::with_capacity(2048),
            })
        }
    }
    fn append(&self, input: &AVAssetWriterInput, sample: &CMSampleBuffer) -> Result<()> {
        unsafe {
            let start = Instant::now();
            while !input.isReadyForMoreMediaData() {
                ensure!(
                    start.elapsed() < Duration::from_millis(300)
                        && self.file.status() == AVAssetWriterStatus::Writing,
                    "Writer stalled: {:?}",
                    self.file.error()
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            ensure!(
                input.appendSampleBuffer(sample),
                "Could not write track: {:?}",
                self.file.error()
            );
        }
        Ok(())
    }
    fn pcm(&mut self, pcm: &[i16]) -> Result<()> {
        self.queued.extend_from_slice(pcm);
        if self.queued.len() < 1024 {
            return Ok(());
        }
        self.flush()
    }
    fn flush(&mut self) -> Result<()> {
        let pcm = &self.queued[..];
        if pcm.is_empty() {
            return Ok(());
        }
        unsafe {
            let size = std::mem::size_of_val(pcm);
            let mut raw = null_mut();
            check(
                CMBlockBuffer::create_with_memory_block(
                    None,
                    null_mut(),
                    size,
                    None,
                    null(),
                    0,
                    size,
                    0,
                    NonNull::from(&mut raw),
                ),
                "PCM allocation",
            )?;
            let data = owned(raw)?;
            check(
                CMBlockBuffer::replace_data_bytes(NonNull::from(&pcm[0]).cast(), &data, 0, size),
                "PCM copy",
            )?;
            let timing = CMSampleTimingInfo {
                duration: CMTime::new(1, 16000),
                presentationTimeStamp: CMTime::new(self.audio_count as i64, 16000),
                decodeTimeStamp: kCMTimeInvalid,
            };
            let mut raw = null_mut();
            check(
                CMSampleBuffer::create_ready(
                    None,
                    Some(&data),
                    Some(&self.format),
                    pcm.len() as _,
                    1,
                    &timing,
                    1,
                    &2,
                    NonNull::from(&mut raw),
                ),
                "PCM packet",
            )?;
            let packet = owned(raw)?;
            self.append(&self.audio, &packet)?;
            self.audio_count += pcm.len() as u64;
        }
        self.queued.clear();
        Ok(())
    }
    fn video(&self, frame: &CMSampleBuffer, ns: u64, until: u64) -> Result<()> {
        unsafe {
            let timing = CMSampleTimingInfo {
                duration: time(until - ns),
                presentationTimeStamp: time(ns),
                decodeTimeStamp: kCMTimeInvalid,
            };
            let mut raw = null_mut();
            check(
                CMSampleBuffer::create_copy_with_new_timing(
                    None,
                    frame,
                    1,
                    &timing,
                    NonNull::from(&mut raw),
                ),
                "Frame timing",
            )?;
            let packet = owned(raw)?;
            self.append(&self.video, &packet)
        }
    }
    fn finish(mut self, end: u64) -> Result<()> {
        self.flush()?;
        unsafe {
            self.file.endSessionAtSourceTime(time(end));
            self.video.markAsFinished();
            self.audio.markAsFinished();
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let done = block2::RcBlock::new(move || {
                let _ = tx.send(());
            });
            self.file.finishWritingWithCompletionHandler(&done);
            rx.recv_timeout(Duration::from_secs(10))
                .context("MP4 finalization stalled")?;
            ensure!(
                self.file.status() == AVAssetWriterStatus::Completed,
                "MP4 finalize: {:?}",
                self.file.error()
            );
        }
        Ok(())
    }
}

pub(crate) struct Encoder(CFRetained<VTCompressionSession>);
impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe { self.0.invalidate() }
    }
}

impl Encoder {
    pub fn new(w: usize, h: usize, codec: u32) -> Result<Self> {
        unsafe {
            let spec = CFDictionary::from_slices(
                &[kVTVideoEncoderSpecification_RequireHardwareAcceleratedVideoEncoder],
                &[CFBoolean::new(true)],
            );
            let mut raw = null_mut();
            check(
                VTCompressionSession::create(
                    None,
                    w as _,
                    h as _,
                    codec,
                    Some(spec.as_ref()),
                    None,
                    None,
                    None,
                    null_mut(),
                    NonNull::from(&mut raw),
                ),
                "Hardware encoder",
            )?;
            let this = Self(owned(raw)?);
            let set = |k: &CFString, v: &CFType| {
                check(
                    VTSessionSetProperty(&this.0, k, Some(v)),
                    "Video configuration",
                )
            };
            set(kVTCompressionPropertyKey_RealTime, CFBoolean::new(true))?;
            set(
                kVTCompressionPropertyKey_AllowFrameReordering,
                CFBoolean::new(false),
            )?;
            set(
                kVTCompressionPropertyKey_ExpectedFrameRate,
                &CFNumber::new_i32(24),
            )?;
            set(
                kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration,
                &CFNumber::new_i32(35),
            )?;
            // Let the codec spend additional bits on edges within a coding unit
            // where available. Not all hardware implements this optional property.
            let _ = set(
                kVTCompressionPropertyKey_SpatialAdaptiveQPLevel,
                &CFNumber::new_i32(kVTQPModulationLevel_Default),
            );
            this.rate(1_200_000)?;

            check(this.0.prepare_to_encode_frames(), "Hardware warmup")?;
            Ok(this)
        }
    }
    fn rate(&self, bps: i32) -> Result<()> {
        unsafe {
            check(
                VTSessionSetProperty(
                    &self.0,
                    kVTCompressionPropertyKey_AverageBitRate,
                    Some(&CFNumber::new_i32(bps)),
                ),
                "Video bitrate",
            )?;
            let window = CFArray::from_retained_objects(&[
                CFNumber::new_i32(bps * 2),
                CFNumber::new_i32(14),
            ]);
            check(
                VTSessionSetProperty(
                    &self.0,
                    kVTCompressionPropertyKey_DataRateLimits,
                    Some(window.as_ref()),
                ),
                "Video peak rate",
            )
        }
    }
    fn compress(
        &self,
        buffer: &CVPixelBuffer,
        ns: u64,
    ) -> Result<Option<CFRetained<CMSampleBuffer>>> {
        // The encoder may complete on another queue. A retained, immutable packet
        // crosses the queue once. CompleteFrames bounds tail latency and memory.
        struct Packet(CFRetained<CMSampleBuffer>);
        unsafe impl Send for Packet {}
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        unsafe {
            let handler = block2::RcBlock::new(
                move |status: i32, _flags: VTEncodeInfoFlags, p: *mut CMSampleBuffer| {
                    let _ = tx.send((
                        status,
                        NonNull::new(p).map(|p| Packet(CFRetained::retain(p))),
                    ));
                },
            );
            check(
                self.0.encode_frame_with_output_handler(
                    buffer,
                    time(ns),
                    kCMTimeInvalid,
                    None,
                    null_mut(),
                    block2::RcBlock::as_ptr(&handler),
                ),
                "Encoding",
            )?;
            check(self.0.complete_frames(time(ns)), "Draining encoder")?;
            let (status, packet) = rx.recv_timeout(Duration::from_secs(1))?;
            check(status, "Hardware compression")?;
            Ok(packet.map(|packet| packet.0))
        }
    }
}

pub struct Movie {
    encoder: Encoder,
    mux: Mux,
    pending: CFRetained<CMSampleBuffer>,
    last: u64,
    pub ink: Ink,
    pub frames: u64,
    pub bytes: u64,
    focus: Focus,
    update: u64,
    rate: i32,
}

// Start generously, then budget from actual compressed packet sizes. Leave
// 10 MB of the decimal 50 MB envelope for AAC, sample tables and overshoot.
fn target(ns: u64, bytes: u64) -> i32 {
    let s = ns as f64 / 1e9;
    let bank = (40e6 - bytes as f64).max(0.);
    let remaining = bank * 8. / (1800. - s).max(3.);
    let burst = 1_050_000. * (-s / 15.).exp();
    (remaining + burst).clamp(72_000., 1_200_000.) as i32
}
impl Movie {
    pub fn new(path: &Path, source: &CVPixelBuffer, pointer: Pointer, codec: u32) -> Result<Self> {
        let (w, h) = (
            CVPixelBufferGetWidth(source),
            CVPixelBufferGetHeight(source),
        );
        let encoder = Encoder::new(w, h, codec)?;
        Self::begin(path, source, pointer, encoder)
    }
    pub fn begin(
        path: &Path,
        source: &CVPixelBuffer,
        pointer: Pointer,
        encoder: Encoder,
    ) -> Result<Self> {
        let (w, h) = (
            CVPixelBufferGetWidth(source),
            CVPixelBufferGetHeight(source),
        );
        let mut focus = Focus::new(w, h)?;
        let first = focus
            .process(source, 0, pointer, 0.0, true, &Ink::default())?
            .context("Missing first frame")?;
        let pending = encoder
            .compress(&first, 0)?
            .context("Encoder dropped first picture")?;
        let bytes = unsafe { pending.total_sample_size() } as u64;
        let mux = Mux::new(path, &pending)?;
        Ok(Self {
            ink: Ink::default(),
            encoder,
            mux,
            pending,
            last: 0,
            frames: 1,
            bytes,
            focus,
            update: 0,
            rate: 1_200_000,
        })
    }
    pub fn pcm(&mut self, pcm: &[i16]) -> Result<()> {
        self.mux.pcm(pcm)
    }
    pub fn frame(
        &mut self,
        source: &CVPixelBuffer,
        ns: u64,
        pointer: Pointer,
        force: bool,
    ) -> Result<()> {
        if ns < self.last + 100_000 {
            return Ok(());
        }
        if ns > self.update + 1_000_000_000 {
            self.rate = target(ns, self.bytes);
            self.encoder.rate(self.rate)?;
            self.update = ns;
        }
        let pressure = (1. - self.rate as f32 / 1_200_000.).clamp(0., 1.);
        let pixel = crate::engine::filtering(|| {
            self.focus.process(
                source,
                ns,
                pointer,
                pressure,
                force || ns - self.last >= 950_000_000,
                &self.ink,
            )
        })?;
        let Some(pixel) = pixel else {
            return Ok(());
        };
        let Some(packet) = self.encoder.compress(&pixel, ns)? else {
            return Ok(());
        };
        self.mux.video(&self.pending, self.last, ns)?;
        self.pending = packet;
        self.last = ns;
        self.bytes += unsafe { self.pending.total_sample_size() } as u64;
        self.frames += 1;
        Ok(())
    }
    pub fn finish(self, end: u64) -> Result<()> {
        // AVAssetWriter ends the presentation at the supplied source time
        // even when a delayed key event overtakes an already submitted packet.
        if end > self.last {
            self.mux.video(&self.pending, self.last, end)?;
        }
        self.mux.finish(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn responds_to_actual_bytes_and_reserves_audio_space() {
        let half = 900_000_000_000;
        assert!(target(0, 0) > target(half, 0));
        assert!(target(half, 10_000_000) > target(half, 20_000_000));
        assert!(target(half, 20_000_000) > target(half, 30_000_000));
        assert!(target(half, 20_000_000) as u64 * 1800 / 8 + 24_000 * 1800 / 8 < 50_000_000);
        assert!(target(1_800_000_000_000, 50_000_000) > 0);
    }
}
