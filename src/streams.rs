//! Prewarmed capture. Call open off the main thread, only after explicit arming.
//! SCK owns the IOSurfaces. Consumers must release old frames promptly.
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{Bool, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{AVAuthorizationStatus, AVCaptureDevice, AVMediaTypeAudio};
use objc2_core_audio_types::*;
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained};
use objc2_core_graphics::*;
use objc2_core_media::*;
use objc2_core_video::*;
use objc2_foundation::{NSArray, NSBundle, NSError, NSObject, NSObjectProtocol, NSString};
use objc2_screen_capture_kit::*;
use std::ptr::{self, NonNull};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

#[derive(Clone)]
pub struct Frame(pub CFRetained<CMSampleBuffer>);

// SCK hands out complete, read-only screen buffers on its dispatch queue. We
// retain the buffer (and hence its surface) before passing it to the encoder.
unsafe impl Send for Frame {}

pub enum Event {
    Video {
        display: u32,
        ns: u64,
        sample: Frame,
    },
    Audio {
        ns: u64,
        pcm: Vec<i16>,
    },
    Idle {
        display: u32,
        ns: u64,
    },
    /// Fatal for the prepared streams. A clip in progress is saved.
    Error(String),
    /// A stream without the microphone stopped. A clip on another display
    /// continues, and capture is prepared again after it.
    Lost {
        display: u32,
        reason: String,
    },
}

type Sender = Arc<dyn Fn(Event) + Send + Sync>;

/// The person stopped capture from the system's screen sharing menu. The
/// recorder reads this directly, so the stop holds whatever the worker does.
pub static STOPPED: AtomicBool = AtomicBool::new(false);

struct Input {
    stream: Retained<SCStream>,
    output: Retained<ContextFrameOutput>,
    filter: Retained<SCContentFilter>,
    video_queue: DispatchRetained<DispatchQueue>,
    size: (usize, usize),
}

pub struct Streams {
    inputs: Vec<Input>,
    topology: Vec<(u32, usize, usize)>,
    mic: String,
    live: Arc<AtomicBool>,
}

// SCStream is not main-thread-bound. Only its owner controls the lifetime.
// Callbacks can run concurrently and touch only the synchronized output ivars.
unsafe impl Send for Streams {}

impl Streams {
    pub fn displays(&self) -> impl Iterator<Item = u32> + '_ {
        self.topology.iter().map(|&(id, _, _)| id)
    }

    pub fn changed(&self) -> bool {
        if self.inputs.is_empty() {
            return false;
        }
        autoreleasepool(|_| {
            topology().as_ref() != Some(&self.topology) || default_mic().as_ref() != Some(&self.mic)
        })
    }

    /// Call once if no normal frame/idle event has crossed the requested stop.
    /// A one-shot screenshot must match our last surface, with a confirmed
    /// post-stop timestamp. Never introduce post-stop pixels into the movie.
    pub fn confirm(&self, display: u32, stop_ns: u64) {
        let Some(input) = self.inputs.iter().find(|i| i.output.ivars().id == display) else {
            return;
        };
        let ivars = input.output.ivars();
        let send = ivars.send.clone();
        let live = self.live.clone();
        let last = ivars.last.clone();
        let queue = input.video_queue.clone();
        let complete = RcBlock::new(move |sample: *mut CMSampleBuffer, error: *mut NSError| {
            if !error.is_null() || !live.load(Ordering::Acquire) {
                return;
            }
            // The callback owns the sample only until it returns.
            let Some(raw) = NonNull::new(sample) else {
                return;
            };
            let shot = Frame(unsafe { CFRetained::retain(raw) });
            let Some(ns) = confirmation_time(&shot.0, stop_ns) else {
                return;
            };
            let (last, live, send) = (last.clone(), live.clone(), send.clone());
            // Check the latest image *after* any already-enqueued stream
            // callbacks. A differing frame cannot establish idle coverage.
            queue.exec_async(move || {
                if !live.load(Ordering::Acquire) {
                    return;
                }
                let previous = last.lock().ok().and_then(|value| value.clone());
                if previous.is_some_and(|frame| same_screen(&frame, &shot))
                    && live.load(Ordering::Acquire)
                {
                    send(Event::Idle { display, ns });
                }
            });
        });
        let config = video_config(input.size);
        unsafe {
            SCScreenshotManager::captureSampleBufferWithFilter_configuration_completionHandler(
                &input.filter,
                &config,
                Some(&complete),
            );
        }
    }
}

impl Drop for Streams {
    fn drop(&mut self) {
        self.live.store(false, Ordering::Release);
        let (tx, rx) = mpsc::channel();
        for input in &self.inputs {
            let signal = tx.clone();
            let stopped = RcBlock::new(move |_: *mut NSError| {
                let _ = signal.send(());
            });
            unsafe {
                input
                    .stream
                    .stopCaptureWithCompletionHandler(Some(&stopped))
            };
        }
        // This is the media worker, never the AppKit thread.
        for _ in &self.inputs {
            if rx.recv_timeout(Duration::from_secs(1)).is_err() {
                break;
            }
        }
    }
}

fn topology() -> Option<Vec<(u32, usize, usize)>> {
    let mut ids = [0; 32];
    let mut n = 0;
    let code = unsafe { CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    if code != CGError::Success || n == 0 {
        return None;
    }
    let active = &mut ids[..n as usize];
    active.sort_unstable();
    Some(
        active
            .iter()
            .map(|&id| (id, CGDisplayPixelsWide(id), CGDisplayPixelsHigh(id)))
            .collect(),
    )
}

fn default_mic() -> Option<String> {
    unsafe {
        Some(
            AVCaptureDevice::defaultDeviceWithMediaType(AVMediaTypeAudio?)?
                .uniqueID()
                .to_string(),
        )
    }
}

/// The microphone rides on one display's stream, and every clip needs it.
/// Prefer a display that cannot be unplugged while another one is recorded.
fn microphone_host(displays: &[u32], builtin: impl Fn(u32) -> bool, main: u32) -> Option<u32> {
    let find = |id| displays.contains(&id).then_some(id);
    (displays.iter().copied().find(|&id| builtin(id)))
        .or_else(|| find(main))
        .or_else(|| displays.first().copied())
}

/// Why nobody can be showing anything right now, if so. Capture rests then:
/// it releases the microphone, which otherwise keeps the Mac from idle sleep.
pub fn away() -> Option<&'static str> {
    use objc2_core_foundation::{CFBoolean, CFString};
    let flag = |info: &CFDictionary, key: &'static str| unsafe {
        let key = CFString::from_static_str(key);
        info.value(ptr::from_ref(&*key).cast())
            .cast::<CFBoolean>()
            .as_ref()
            .map(CFBoolean::value)
    };
    if let Some(info) = CGSessionCopyCurrentDictionary() {
        // Undocumented but long-stable keys. A missing key means "no".
        if flag(&info, "CGSSessionScreenIsLocked") == Some(true) {
            return Some("Screen locked");
        }
        if flag(&info, "kCGSSessionOnConsoleKey") == Some(false) {
            return Some("Another user is active");
        }
    }
    // Sleeping displays are online but not active.
    let mut ids = [0; 32];
    let mut n = 0;
    let code = unsafe { CGGetOnlineDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) };
    (code == CGError::Success && n > 0 && ids[..n as usize].iter().all(|&id| CGDisplayIsAsleep(id)))
        .then_some("Display asleep")
}

/// Non-prompting permission checks for the welcome screen. Actual requests
/// still go through the normal streaming worker, only after activation.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Access {
    pub microphone: bool,
    pub screen: bool,
}
pub fn access() -> Access {
    Access {
        microphone: unsafe {
            AVMediaTypeAudio.is_some_and(|audio| {
                AVCaptureDevice::authorizationStatusForMediaType(audio)
                    == AVAuthorizationStatus::Authorized
            })
        },
        screen: CGPreflightScreenCaptureAccess(),
    }
}

pub fn permissions() -> Result<(), String> {
    let allowed = unsafe {
        let audio = AVMediaTypeAudio.ok_or("Microphone capture is unavailable.")?;
        match AVCaptureDevice::authorizationStatusForMediaType(audio) {
            AVAuthorizationStatus::Authorized => true,
            AVAuthorizationStatus::NotDetermined => {
                let (tx, rx) = mpsc::channel();
                let callback = RcBlock::new(move |ok: Bool| {
                    let _ = tx.send(ok.as_bool());
                });
                AVCaptureDevice::requestAccessForMediaType_completionHandler(audio, &callback);
                rx.recv_timeout(Duration::from_secs(90)).unwrap_or(false)
            }
            _ => false,
        }
    };
    if !allowed {
        return Err("Allow Microphone in System Settings, then arm cƒ again.".into());
    }
    if !CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess() {
        return Err("Allow Screen Recording in System Settings, then reopen cƒ.".into());
    }
    Ok(())
}

// An immutable snapshot can move from the SCK completion queue to the worker.
struct Snapshot(Retained<SCShareableContent>);
unsafe impl Send for Snapshot {}

fn snapshot(own_only: bool) -> Result<Retained<SCShareableContent>, String> {
    let (tx, rx) = mpsc::channel();
    unsafe {
        let ready = RcBlock::new(
            move |content: *mut SCShareableContent, error: *mut NSError| {
                let result = Retained::retain(content).map(Snapshot).ok_or_else(|| {
                    error.as_ref().map_or_else(
                        || "Screen capture unavailable.".to_owned(),
                        |e| e.localizedDescription().to_string(),
                    )
                });
                let _ = tx.send(result);
            },
        );
        if own_only {
            SCShareableContent::getCurrentProcessShareableContentWithCompletionHandler(&ready);
        } else {
            SCShareableContent::getShareableContentWithCompletionHandler(&ready);
        }
    }
    Ok(rx
        .recv_timeout(Duration::from_secs(10))
        .map_err(|_| "Display discovery timed out.")??
        .0)
}

fn exclusions(content: &SCShareableContent) -> Vec<Retained<SCRunningApplication>> {
    let bundle = NSBundle::mainBundle().bundleIdentifier();
    unsafe {
        content
            .applications()
            .iter()
            .filter(|app| {
                app.processID() == std::process::id() as i32
                    || bundle
                        .as_ref()
                        .is_some_and(|id| !id.is_empty() && *id == app.bundleIdentifier())
            })
            .collect()
    }
}

fn exclude_self(
    content: &SCShareableContent,
) -> Result<Retained<NSArray<SCRunningApplication>>, String> {
    let mut exclude = exclusions(content);
    let own = |app: &Retained<SCRunningApplication>| unsafe {
        app.processID() == std::process::id() as i32
    };
    if !exclude.iter().any(own) {
        exclude.extend(exclusions(&*snapshot(true)?));
    }
    if !exclude.iter().any(own) {
        return Err("Could not exclude cƒ windows. Reopen the library and arm again.".into());
    }
    Ok(NSArray::from_retained_slice(&exclude))
}
fn display_filter(
    screen: &SCDisplay,
    excluded: &NSArray<SCRunningApplication>,
) -> Retained<SCContentFilter> {
    unsafe {
        SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(
            SCContentFilter::alloc(),
            screen,
            excluded,
            &NSArray::new(),
        )
    }
}

// Metadata only. No screen samples or microphone input.
pub fn check_windows() -> Result<usize, String> {
    let content = snapshot(false)?;
    let excluded = exclude_self(&content)?;
    let own = |app: &SCRunningApplication| unsafe { app.processID() == std::process::id() as i32 };
    unsafe {
        let windows = content
            .windows()
            .iter()
            .filter(|w| w.isOnScreen() && w.owningApplication().is_some_and(|app| own(&app)))
            .count();
        let displays = content.displays();
        if displays.is_empty() {
            return Err("No screen".into());
        }
        for screen in displays.iter() {
            let filter = display_filter(&screen, &excluded);
            if filter.includedApplications().iter().any(|app| own(&app))
                || filter
                    .includedWindows()
                    .iter()
                    .any(|w| w.owningApplication().is_some_and(|app| own(&app)))
            {
                return Err("Self-exclusion failed".into());
            }
        }
        Ok(windows)
    }
}

pub fn open(
    live: Arc<AtomicBool>,
    send: impl Fn(Event) + Send + Sync + 'static,
) -> Result<Streams, String> {
    autoreleasepool(|_| {
        if crate::exercise::rehearsal() {
            let frame = crate::exercise::surface().map_err(|e| e.to_string())?;
            let topology = topology().ok_or("No display")?;
            let ids: Vec<_> = topology.iter().map(|(id, _, _)| *id).collect();
            let running = live.clone();
            std::thread::Builder::new()
                .name("synthetic-input".into())
                .spawn(move || {
                    let start = crate::engine::clock();
                    for &display in &ids {
                        send(Event::Video {
                            display,
                            ns: start,
                            sample: frame.clone(),
                        })
                    }
                    let mut ns = start;
                    let interrupt =
                        crate::exercise::INTERRUPT_MS.load(Ordering::Relaxed) * 1_000_000;
                    while running.load(Ordering::Acquire) {
                        std::thread::sleep(Duration::from_millis(10));
                        let now = crate::engine::clock();
                        if interrupt > 0 && now - start >= interrupt {
                            send(Event::Error("Screen capture stopped.".into()));
                            return;
                        }
                        let count = ((now - ns) / 62500).min(16000);
                        let pcm = (0..count)
                            .map(|i| {
                                ((((ns - start) / 62500 + i) as f64 * 0.1728).sin() * 1200.) as i16
                            })
                            .collect();
                        send(Event::Audio { ns, pcm });
                        ns += count * 62500;
                        if crate::exercise::MOVING.load(Ordering::Relaxed) {
                            continue;
                        }
                        for &display in &ids {
                            send(Event::Idle { display, ns })
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
            return Ok(Streams {
                live,
                inputs: vec![],
                topology,
                mic: String::new(),
            });
        }
        let check = || {
            live.load(Ordering::Acquire)
                .then_some(())
                .ok_or("Arming cancelled")
        };
        check()?;
        permissions()?;
        check()?;
        let send: Sender = Arc::new(send);
        let mut streams = Streams {
            inputs: Vec::new(),
            topology: topology().ok_or("No active screen.")?,
            mic: default_mic().ok_or("No default microphone.")?,
            live: live.clone(),
        };
        let content = snapshot(false)?;
        let excluded = exclude_self(&content)?;
        let displays = unsafe { content.displays() };
        let ids: Vec<_> = streams.displays().collect();
        let host = microphone_host(&ids, |id| CGDisplayIsBuiltin(id), CGMainDisplayID());
        for &(id, _, _) in &streams.topology {
            let screen = displays
                .iter()
                .find(|d| unsafe { d.displayID() == id })
                .ok_or("A display changed while arming. Try again.")?;
            let with_mic = Some(id) == host;
            unsafe {
                let filter = display_filter(&screen, &excluded);
                let size = dimensions(screen.width(), screen.height(), filter.pointPixelScale())?;
                let config = video_config(size);
                // Unspecified microphoneCaptureDeviceID means system default. SCK
                // delivers native microphone PCM regardless of config.sampleRate.
                config.setCaptureMicrophone(with_mic);
                let output =
                    ContextFrameOutput::new(id, with_mic, send.clone(), streams.live.clone());
                let stream = SCStream::initWithFilter_configuration_delegate(
                    SCStream::alloc(),
                    &filter,
                    &config,
                    Some(ProtocolObject::from_ref(&*output)),
                );
                let video_queue = DispatchQueue::new("cf.video", None);
                let register = |kind, queue: &DispatchQueue| {
                    stream
                        .addStreamOutput_type_sampleHandlerQueue_error(
                            ProtocolObject::from_ref(&*output),
                            kind,
                            Some(queue),
                        )
                        .map_err(|e| e.localizedDescription().to_string())
                };
                register(SCStreamOutputType::Screen, &video_queue)?;
                if with_mic {
                    register(
                        SCStreamOutputType::Microphone,
                        &DispatchQueue::new("cf.mic", None),
                    )?;
                }
                let (tx, rx) = mpsc::channel();
                let ready = RcBlock::new(move |error: *mut NSError| {
                    let _ = tx.send(error.as_ref().map(|e| e.localizedDescription().to_string()));
                });
                check()?;
                stream.startCaptureWithCompletionHandler(Some(&ready));
                streams.inputs.push(Input {
                    stream,
                    output,
                    filter,
                    video_queue,
                    size,
                });
                if let Some(error) = rx
                    .recv_timeout(Duration::from_secs(10))
                    .map_err(|_| "Starting capture timed out.")?
                {
                    return Err(error);
                }
            }
        }
        Ok(streams)
    })
}

fn video_config((w, h): (usize, usize)) -> Retained<SCStreamConfiguration> {
    unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth(w);
        config.setHeight(h);
        config.setMinimumFrameInterval(CMTime::new(1, 30));
        config.setPixelFormat(kCVPixelFormatType_32BGRA);
        config.setColorSpaceName(kCGColorSpaceSRGB);
        config.setShowsCursor(true);
        config.setQueueDepth(6);
        config.setCapturesAudio(false);
        config
    }
}

fn dimensions(w: isize, h: isize, scale: f32) -> Result<(usize, usize), String> {
    if w < 2 || h < 2 {
        return Err("Display has no visible area.".into());
    }
    let ratio = f64::from(scale.max(1.0)).min(1600.0 / w.max(h) as f64);
    let even = |value: isize| ((value as f64 * ratio / 2.).round() as usize * 2).max(2);
    Ok((even(w), even(h)))
}

#[derive(Debug, PartialEq)]
enum Picture {
    New,
    Unchanged,
    Nothing,
}

/// Only a stopped stream ends capture. Display sleep, the lock screen, a mode
/// change or a system screenshot can blank or suspend a stream for a moment.
/// Those frames show nothing new. The stream resumes, or its delegate reports
/// a real stop, which the recorder answers by preparing new streams.
fn picture(status: SCFrameStatus) -> Result<Picture, &'static str> {
    match status {
        SCFrameStatus::Complete | SCFrameStatus::Started => Ok(Picture::New),
        SCFrameStatus::Idle => Ok(Picture::Unchanged),
        SCFrameStatus::Stopped => Err("Screen capture stopped."),
        _ => Ok(Picture::Nothing),
    }
}

struct Output {
    id: u32,
    /// The stream that also carries the microphone. Every clip needs it.
    mic: bool,
    /// This stream alone has stopped.
    stopped: AtomicBool,
    send: Sender,
    live: Arc<AtomicBool>,
    last: Arc<Mutex<Option<Frame>>>,
    resampler: Mutex<Resampler>,
}

impl Output {
    fn fail(&self, message: String) {
        if !self.mic {
            if !self.stopped.swap(true, Ordering::AcqRel) && self.live.load(Ordering::Acquire) {
                (self.send)(Event::Lost {
                    display: self.id,
                    reason: message,
                });
            }
        } else if self.live.swap(false, Ordering::AcqRel) {
            (self.send)(Event::Error(message));
        }
    }

    fn ended(&self, code: isize, message: String) {
        if code == SCStreamErrorCode::UserStopped.0 {
            STOPPED.store(true, Ordering::Release);
            if self.live.swap(false, Ordering::AcqRel) {
                (self.send)(Event::Error("Capture stopped from the menu bar.".into()));
            }
        } else {
            self.fail(message);
        }
    }

    fn event(
        &self,
        stream: &SCStream,
        sample: &CMSampleBuffer,
        kind: SCStreamOutputType,
    ) -> Result<Option<Event>, &'static str> {
        if !unsafe { sample.is_valid() } {
            return Ok(None);
        }
        let display = self.id;
        match kind {
            SCStreamOutputType::Screen => {
                let (status, time) = frame_info(sample).ok_or("Missing display frame metadata.")?;
                let ns = time.or_else(|| presentation_ns(stream, sample));
                match picture(status)? {
                    Picture::Unchanged => Ok(ns.map(|ns| Event::Idle { display, ns })),
                    Picture::Nothing => Ok(None),
                    Picture::New => unsafe {
                        if sample.image_buffer().is_none() {
                            return Ok(None);
                        }
                        let ns = ns.ok_or("Missing display time.")?;
                        let sample = Frame(CFRetained::retain(NonNull::from(sample)));
                        *self.last.lock().map_err(|_| "Display interrupted.")? =
                            Some(sample.clone());
                        Ok(Some(Event::Video {
                            display,
                            ns,
                            sample,
                        }))
                    },
                }
            }
            SCStreamOutputType::Microphone => {
                if unsafe { sample.num_samples() } == 0 {
                    return Ok(None);
                }
                let ns = presentation_ns(stream, sample).ok_or("Missing microphone time.")?;
                let (rate, mono) = microphone(sample)?;
                let mut resampler = self
                    .resampler
                    .lock()
                    .map_err(|_| "Microphone conversion interrupted.")?;
                let (ns, pcm) = resampler.convert(ns, rate, &mono);
                Ok((!pcm.is_empty()).then_some(Event::Audio { ns, pcm }))
            }
            _ => Ok(None),
        }
    }
}

define_class!(
    // The delegate is an ordinary NSObject. SCK may invoke these selectors
    // from separate dispatch queues. All shared mutable state is synchronized.
    #[unsafe(super = NSObject)]
    #[ivars = Output]
    struct ContextFrameOutput;
    unsafe impl NSObjectProtocol for ContextFrameOutput {}
    unsafe impl SCStreamDelegate for ContextFrameOutput {
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            let output = self.ivars();
            output.ended(error.code(), error.localizedDescription().to_string());
        }
    }
    unsafe impl SCStreamOutput for ContextFrameOutput {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn sample(&self, stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            let output = self.ivars();
            if !output.live.load(Ordering::Acquire) || output.stopped.load(Ordering::Acquire) {
                return;
            }
            match output.event(stream, sample, kind) {
                Ok(Some(event)) if output.live.load(Ordering::Acquire) => (output.send)(event),
                Ok(_) => {}
                Err(why) => output.fail(why.into()),
            }
        }
    }
);

impl ContextFrameOutput {
    fn new(id: u32, mic: bool, send: Sender, live: Arc<AtomicBool>) -> Retained<Self> {
        let output = Self::alloc().set_ivars(Output {
            id,
            mic,
            stopped: AtomicBool::new(false),
            send,
            live,
            last: Arc::default(),
            resampler: Mutex::new(Resampler::default()),
        });
        unsafe { msg_send![super(output), init] }
    }
}

fn nanoseconds(time: CMTime) -> Option<u64> {
    if time.timescale <= 0
        || time.value < 0
        || !time.flags.contains(CMTimeFlags::Valid)
        || time.flags.intersects(CMTimeFlags::ImpliedValueFlagsMask)
    {
        return None;
    }
    u64::try_from(i128::from(time.value) * 1_000_000_000 / i128::from(time.timescale)).ok()
}

fn presentation_ns(stream: &SCStream, sample: &CMSampleBuffer) -> Option<u64> {
    unsafe {
        let pts = sample.presentation_time_stamp();
        let host = CMClock::host_time_clock();
        let time = if let Some(clock) = stream.synchronizationClock() {
            CMSyncConvertTime(pts, &clock, &host)
        } else {
            pts
        };
        nanoseconds(time)
    }
}

fn frame_info(sample: &CMSampleBuffer) -> Option<(SCFrameStatus, Option<u64>)> {
    // SCK's frame attachments are CFDictionary<NSString, ...>. These two
    // fields contain NSNumber. DisplayTime is mach ticks, not nanoseconds.
    unsafe {
        let array = sample.sample_attachments_array(false)?;
        if array.count() == 0 {
            return None;
        }
        let info = array.value_at_index(0).cast::<CFDictionary>().as_ref()?;
        let field = |key: &NSString| {
            info.value(ptr::from_ref(key).cast())
                .cast::<CFNumber>()
                .as_ref()?
                .as_i64()
        };
        let status = SCFrameStatus(field(SCStreamFrameInfoStatus)? as isize);
        let time = field(SCStreamFrameInfoDisplayTime)
            .filter(|&ticks| ticks > 0)
            .and_then(|ticks| nanoseconds(CMClock::make_host_time_from_system_units(ticks as u64)));
        Some((status, time))
    }
}

fn confirmation_time(sample: &CMSampleBuffer, stop_ns: u64) -> Option<u64> {
    unsafe {
        if !sample.is_valid() {
            return None;
        }
        let attached = match frame_info(sample) {
            Some((SCFrameStatus::Complete | SCFrameStatus::Started, time)) => time,
            Some(_) => return None,
            None => None,
        };
        let ns = attached.or_else(|| nanoseconds(sample.presentation_time_stamp()))?;
        let now = nanoseconds(CMClock::host_time_clock().time())?;
        (stop_ns..=now).contains(&ns).then_some(ns)
    }
}

fn same_screen(previous: &Frame, shot: &Frame) -> bool {
    unsafe {
        let (Some(a), Some(b)) = (previous.0.image_buffer(), shot.0.image_buffer()) else {
            return false;
        };
        same_pixels(&a, &b)
    }
}

fn same_pixels(a: &CVPixelBuffer, b: &CVPixelBuffer) -> bool {
    let flags = CVPixelBufferLockFlags::ReadOnly;
    let (w, h) = (CVPixelBufferGetWidth(a), CVPixelBufferGetHeight(a));
    if w == 0
        || h == 0
        || w != CVPixelBufferGetWidth(b)
        || h != CVPixelBufferGetHeight(b)
        || [a, b]
            .iter()
            .any(|p| CVPixelBufferGetPixelFormatType(p) != kCVPixelFormatType_32BGRA)
    {
        return false;
    }
    // IOSurface row strides may differ. Ignore padding; compare every visible
    // byte. Lock only during this rare fallback, never on the warm path.
    unsafe {
        if CVPixelBufferLockBaseAddress(a, flags) != 0 {
            return false;
        }
        if CVPixelBufferLockBaseAddress(b, flags) != 0 {
            CVPixelBufferUnlockBaseAddress(a, flags);
            return false;
        }
        let left = CVPixelBufferGetBaseAddress(a).cast::<u8>();
        let right = CVPixelBufferGetBaseAddress(b).cast::<u8>();
        let stride_a = CVPixelBufferGetBytesPerRow(a);
        let stride_b = CVPixelBufferGetBytesPerRow(b);
        let equal = !left.is_null()
            && !right.is_null()
            && (0..h).all(|row| {
                std::slice::from_raw_parts(left.add(stride_a * row), w * 4)
                    == std::slice::from_raw_parts(right.add(stride_b * row), w * 4)
            });
        CVPixelBufferUnlockBaseAddress(b, flags);
        CVPixelBufferUnlockBaseAddress(a, flags);
        equal
    }
}

// AudioBufferList ends in a flexible array. Allocate space for a multichannel
// interface, and keep the returned CMBlockBuffer alive while reading its planes.
#[repr(C)]
struct Planes {
    count: u32,
    buffers: [AudioBuffer; 32],
}

fn microphone(sample: &CMSampleBuffer) -> Result<(u32, Vec<f32>), &'static str> {
    const INVALID: &str = "Unsupported microphone PCM format.";
    unsafe {
        let format = sample.format_description().ok_or(INVALID)?;
        let desc = CMAudioFormatDescriptionGetStreamBasicDescription(&format)
            .as_ref()
            .ok_or(INVALID)?;
        let frames = usize::try_from(sample.num_samples()).map_err(|_| INVALID)?;
        if desc.mFormatID != kAudioFormatLinearPCM
            || desc.mFormatFlags & kAudioFormatFlagIsBigEndian != 0
            || !(8_000.0..=384_000.0).contains(&desc.mSampleRate)
            || !(1..=32).contains(&desc.mChannelsPerFrame)
            || frames > 384_000
        {
            return Err(INVALID);
        }

        let mut list: Planes = std::mem::zeroed();
        let mut block = ptr::null_mut();
        // CoreMedia can reject *larger* lists as kCMSampleBufferError_ArrayTooSmall.
        // Query the exact layout, including the alignment before mBuffers.
        let mut needed = 0;
        let result = sample.audio_buffer_list_with_retained_block_buffer(
            &mut needed,
            ptr::null_mut(),
            0,
            None,
            None,
            0,
            ptr::null_mut(),
        );
        if result != 0 || !(size_of::<AudioBufferList>()..=size_of::<Planes>()).contains(&needed) {
            return Err(INVALID);
        }
        let result = sample.audio_buffer_list_with_retained_block_buffer(
            ptr::null_mut(),
            ptr::from_mut(&mut list).cast(),
            needed,
            None,
            None,
            0,
            &mut block,
        );
        let _retained = NonNull::new(block)
            .map(|p| CFRetained::from_raw(p))
            .ok_or(INVALID)?;
        if result != 0 || !(1..=32).contains(&list.count) {
            return Err(INVALID);
        }

        let mut mono = vec![0f32; frames];
        let mut total = 0;
        for plane in &list.buffers[..list.count as usize] {
            let channels = plane.mNumberChannels;
            if plane.mData.is_null() || !(1..=32).contains(&channels) {
                return Err(INVALID);
            }
            let bytes =
                std::slice::from_raw_parts(plane.mData.cast::<u8>(), plane.mDataByteSize as usize);
            mix_plane(&mut mono, bytes, channels, desc).ok_or(INVALID)?;
            total += channels;
        }
        if total != desc.mChannelsPerFrame {
            return Err(INVALID);
        }
        for x in &mut mono {
            *x /= total as f32;
        }
        Ok((desc.mSampleRate.round() as u32, mono))
    }
}

fn mix_plane(
    mono: &mut [f32],
    bytes: &[u8],
    channels: u32,
    desc: &AudioStreamBasicDescription,
) -> Option<()> {
    let width = (desc.mBytesPerFrame / channels) as usize;
    if !(1..=8).contains(&width) || width * channels as usize != desc.mBytesPerFrame as usize {
        return None;
    }
    let bytes = bytes.get(..mono.len() * desc.mBytesPerFrame as usize)?;
    let float = desc.mFormatFlags & kAudioFormatFlagIsFloat != 0;
    if !float && desc.mFormatFlags & kAudioFormatFlagIsSignedInteger == 0 {
        return None;
    }
    for (chunk, value) in bytes.chunks_exact(desc.mBytesPerFrame as usize).zip(mono) {
        for x in chunk.chunks_exact(width) {
            *value += match (float, width, desc.mBitsPerChannel) {
                (true, 4, 32) => f32::from_le_bytes(x.try_into().ok()?),
                (true, 8, 64) => f64::from_le_bytes(x.try_into().ok()?) as f32,
                (false, 2, 16) => i16::from_le_bytes(x.try_into().ok()?) as f32 / 32768.,
                (false, 3, 24) => i32::from_le_bytes([0, x[0], x[1], x[2]]) as f32 / 2147483648.,
                (false, 4, 24) if desc.mFormatFlags & kAudioFormatFlagIsAlignedHigh == 0 => {
                    i32::from_le_bytes([0, x[0], x[1], x[2]]) as f32 / 2147483648.
                }
                (false, 4, 24 | 32) => i32::from_le_bytes(x.try_into().ok()?) as f32 / 2147483648.,
                _ => return None,
            };
        }
    }
    Some(())
}

const OUT_HZ: usize = 16_000;
const HALF: usize = 32;
const PHASES: usize = 160;

// Windowed sinc low-pass. Preserve fractional input position between packets
// (especially 44.1 kHz), and timestamp the kernel center, not the callback.
// A real device discontinuity resets history and remains visible in the PTS.
#[derive(Default)]
struct Resampler {
    rate: u32,
    end_ns: u64,
    next_output: Option<u64>,
    history: Vec<f32>,
    position: usize,
    kernel: Vec<[f32; HALF * 2]>,
}

impl Resampler {
    fn new(rate: u32) -> Self {
        use std::f64::consts::PI;
        let cutoff = 0.91 * (OUT_HZ as f64 / f64::from(rate)).min(1.);
        let kernel = (0..PHASES)
            .map(|phase| {
                let mut weights = std::array::from_fn(|i| {
                    let t = i as f64 - (HALF - 1) as f64 - phase as f64 / PHASES as f64;
                    let sinc = if t == 0. {
                        cutoff
                    } else {
                        (PI * cutoff * t).sin() / (PI * t)
                    };
                    (sinc * (0.5 + 0.5 * (PI * t / HALF as f64).cos())) as f32
                });
                let norm: f32 = weights.iter().sum();
                for k in &mut weights {
                    *k /= norm;
                }
                weights
            })
            .collect();
        Self {
            rate,
            end_ns: 0,
            next_output: None,
            history: vec![0.; HALF - 1],
            position: (HALF - 1) * OUT_HZ,
            kernel,
        }
    }

    fn convert(&mut self, ns: u64, rate: u32, input: &[f32]) -> (u64, Vec<i16>) {
        if self.rate != rate || ns.abs_diff(self.end_ns) > 2_000_000 {
            *self = Self::new(rate);
        }
        self.end_ns = ns + input.len() as u64 * 1_000_000_000 / u64::from(rate);
        let offset = self.position as i64 - (self.history.len() * OUT_HZ) as i64;
        let measured =
            ns.saturating_add_signed(offset * 1_000_000_000 / (OUT_HZ as i64 * i64::from(rate)));
        // 512 frames at 48 kHz span a fractional number of nanoseconds.
        // Rounding every callback independently can make adjacent buffers
        // overlap by 1 ns. A half-open cut then loses a whole sample and
        // inserts a zero 31.25 times per second. Give continuous PCM one
        // 16 kHz clock, also when a shortcut bisects a packet.
        let first = self.next_output.unwrap_or(measured);
        // Follow slow hardware clock drift by gently adjusting sinc phase.
        // A positive error means input time is ahead. Consume slightly less
        // input per output sample. Ignore timestamp quantization entirely.
        let error = measured as i64 - first as i64;
        let correction = (error.clamp(-500_000, 500_000) * i64::from(rate)) / 500_000_000;
        let step = (i64::from(rate) - correction) as usize;
        self.history.extend_from_slice(input);
        let mut out = Vec::with_capacity(input.len() * OUT_HZ / rate as usize + 1);
        while self.position / OUT_HZ + HALF < self.history.len() {
            let start = self.position / OUT_HZ + 1 - HALF;
            let weights = &self.kernel[(self.position % OUT_HZ) * PHASES / OUT_HZ];
            let value: f32 = self.history[start..]
                .iter()
                .zip(weights)
                .map(|(x, w)| x * w)
                .sum();
            out.push((value * 32768.).round() as i16);
            self.position += step;
        }
        let discard = self.position / OUT_HZ + 1 - HALF;
        self.history.drain(..discard);
        self.position -= discard * OUT_HZ;
        self.next_output = Some(first + out.len() as u64 * (1_000_000_000 / OUT_HZ as u64));
        (first, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stopped_display_stream_spares_the_others() {
        let (tx, rx) = mpsc::channel();
        let send: Sender = Arc::new(move |e| tx.send(e).unwrap());
        let live = Arc::new(AtomicBool::new(true));
        let a = ContextFrameOutput::new(1, true, send.clone(), live.clone());
        let b = ContextFrameOutput::new(2, false, send.clone(), live.clone());
        let c = ContextFrameOutput::new(3, false, send, live.clone());
        assert!(a.respondsToSelector(objc2::sel!(stream:didOutputSampleBuffer:ofType:)));
        assert!(a.respondsToSelector(objc2::sel!(stream:didStopWithError:)));
        b.ivars().fail("unplugged".into());
        b.ivars().fail("again".into());
        assert!(live.load(Ordering::Acquire));
        assert!(
            matches!(rx.try_recv(), Ok(Event::Lost { display: 2, reason }) if reason == "unplugged")
        );
        assert!(rx.try_recv().is_err());
        a.ivars().fail("first".into());
        c.ivars().fail("second".into());
        a.ivars().fail("third".into());
        assert!(matches!(rx.try_recv(), Ok(Event::Error(s)) if s == "first"));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_stop_from_the_menu_bar_ends_every_stream_and_is_remembered() {
        let (tx, rx) = mpsc::channel();
        let send: Sender = Arc::new(move |e| tx.send(e).unwrap());
        let live = Arc::new(AtomicBool::new(true));
        let a = ContextFrameOutput::new(1, true, send.clone(), live.clone());
        let b = ContextFrameOutput::new(2, false, send, live.clone());
        b.ivars()
            .ended(SCStreamErrorCode::UserStopped.0, "stopped".into());
        a.ivars()
            .ended(SCStreamErrorCode::UserStopped.0, "stopped".into());
        assert!(STOPPED.swap(false, Ordering::AcqRel));
        assert!(!live.load(Ordering::Acquire));
        assert!(matches!(rx.try_recv(), Ok(Event::Error(_))));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_microphone_rides_on_a_display_that_stays() {
        let builtin = |id| id == 7;
        assert_eq!(microphone_host(&[3, 7, 9], builtin, 9), Some(7));
        assert_eq!(microphone_host(&[3, 9], builtin, 9), Some(9));
        assert_eq!(microphone_host(&[3, 9], builtin, 1), Some(3));
        assert_eq!(microphone_host(&[], builtin, 1), None);
    }

    #[test]
    fn core_media_round_trip_no_devices() {
        use objc2_core_foundation::CFMutableDictionary;
        unsafe {
            // Construct a two-plane float packet just as a native microphone can
            // deliver it. No hardware, privacy prompts, or file I/O.
            let mut desc = AudioStreamBasicDescription {
                mSampleRate: 48_000.,
                mFormatID: kAudioFormatLinearPCM,
                mFormatFlags: kAudioFormatFlagIsFloat
                    | kAudioFormatFlagIsPacked
                    | kAudioFormatFlagIsNonInterleaved,
                mBytesPerPacket: 4,
                mFramesPerPacket: 1,
                mBytesPerFrame: 4,
                mChannelsPerFrame: 2,
                mBitsPerChannel: 32,
                mReserved: 0,
            };
            let mut format = ptr::null();
            assert_eq!(
                CMAudioFormatDescriptionCreate(
                    None,
                    NonNull::from(&mut desc),
                    0,
                    ptr::null(),
                    0,
                    ptr::null(),
                    None,
                    NonNull::from(&mut format)
                ),
                0
            );
            let format = CFRetained::from_raw(NonNull::new(format.cast_mut()).unwrap());
            let mut buffer = ptr::null_mut();
            let timing = CMSampleTimingInfo {
                duration: CMTime::new(1, 48_000),
                presentationTimeStamp: CMTime::new(3, 2),
                decodeTimeStamp: kCMTimeInvalid,
            };
            assert_eq!(
                CMSampleBuffer::create(
                    None,
                    None,
                    false,
                    None,
                    ptr::null_mut(),
                    Some(&format),
                    100,
                    1,
                    &timing,
                    0,
                    ptr::null(),
                    NonNull::from(&mut buffer)
                ),
                0
            );
            let sample = CFRetained::from_raw(NonNull::new(buffer).unwrap());
            let mut list: Planes = std::mem::zeroed();
            list.count = 2;
            let mut data = [[0.75f32; 100], [-0.25; 100]];
            for (plane, floats) in list.buffers.iter_mut().zip(&mut data) {
                *plane = AudioBuffer {
                    mNumberChannels: 1,
                    mDataByteSize: 400,
                    mData: floats.as_mut_ptr().cast(),
                };
            }
            assert_eq!(
                sample.set_data_buffer_from_audio_buffer_list(
                    None,
                    None,
                    0,
                    NonNull::from(&mut list).cast()
                ),
                0
            );
            assert_eq!(sample.set_data_ready(), 0);
            assert_eq!(
                nanoseconds(sample.presentation_time_stamp()),
                Some(1_500_000_000)
            );
            assert_eq!(microphone(&sample), Ok((48_000, vec![0.25; 100])));
            assert_eq!(
                confirmation_time(&sample, 1_500_000_000),
                Some(1_500_000_000)
            );
            assert_eq!(confirmation_time(&sample, 1_500_000_001), None);

            // SCK attaches display event timestamps in mach units. Verify the
            // metadata reader and conversion with synthetic attachments.
            let array = sample.sample_attachments_array(true).unwrap();
            let info = array
                .value_at_index(0)
                .cast::<CFMutableDictionary>()
                .as_ref();
            let ticks = CMClock::convert_host_time_to_system_units(timing.presentationTimeStamp);
            for (key, n) in [
                (SCStreamFrameInfoStatus, SCFrameStatus::Idle.0 as i64),
                (SCStreamFrameInfoDisplayTime, ticks as i64),
            ] {
                CFMutableDictionary::set_value(
                    info,
                    ptr::from_ref(key).cast(),
                    ptr::from_ref(&*CFNumber::new_i64(n)).cast(),
                );
            }
            assert_eq!(
                frame_info(&sample),
                Some((SCFrameStatus::Idle, Some(1_500_000_000)))
            );
            assert_eq!(confirmation_time(&sample, 0), None);
        }
    }

    #[test]
    fn idle_check_rejects_a_single_pixel_difference() {
        let image = |padding: u8, last: u8| unsafe {
            let mut raw = ptr::null_mut();
            assert_eq!(
                CVPixelBufferCreate(
                    None,
                    30,
                    16,
                    kCVPixelFormatType_32BGRA,
                    None,
                    NonNull::from(&mut raw)
                ),
                0
            );
            let image = CFRetained::from_raw(NonNull::new(raw).unwrap());
            let flags = CVPixelBufferLockFlags::empty();
            assert_eq!(CVPixelBufferLockBaseAddress(&image, flags), 0);
            let stride = CVPixelBufferGetBytesPerRow(&image);
            let bytes = CVPixelBufferGetBaseAddress(&image).cast::<u8>();
            for row in 0..16 {
                let line = std::slice::from_raw_parts_mut(bytes.add(row * stride), stride);
                line[..120].fill(42);
                line[120..].fill(padding);
            }
            *bytes.add(15 * stride + 119) = last;
            assert_eq!(CVPixelBufferUnlockBaseAddress(&image, flags), 0);
            image
        };
        let reference = image(0, 42);
        assert!(same_pixels(&reference, &image(255, 42)));
        assert!(!same_pixels(&reference, &image(0, 43)));
    }

    #[test]
    fn only_a_stopped_stream_ends_capture() {
        use SCFrameStatus as S;
        assert_eq!(picture(S::Complete), Ok(Picture::New));
        assert_eq!(picture(S::Started), Ok(Picture::New));
        assert_eq!(picture(S::Idle), Ok(Picture::Unchanged));
        // Display sleep, locking and reconfiguration used to end capture.
        assert_eq!(picture(S::Blank), Ok(Picture::Nothing));
        assert_eq!(picture(S::Suspended), Ok(Picture::Nothing));
        assert_eq!(picture(S(99)), Ok(Picture::Nothing));
        assert!(picture(S::Stopped).is_err());
    }

    #[test]
    fn fit_even_retina_and_rotated_displays() {
        assert_eq!(dimensions(1512, 982, 2.0), Ok((1600, 1040)));
        assert_eq!(dimensions(1080, 1920, 1.0), Ok((900, 1600)));
        assert_eq!(dimensions(1280, 720, 1.0), Ok((1280, 720)));
        assert!(dimensions(1920, 0, 1.0).is_err());
    }

    #[test]
    fn packet_boundaries_preserve_timing_and_reject_aliases() {
        for rate in [8_000u32, 16_000, 44_100, 48_000, 96_000] {
            let mut resampler = Resampler::default();
            let mut out = vec![];
            let wave: Vec<_> = (0..rate)
                .map(|i| {
                    let t = std::f32::consts::TAU * i as f32 / rate as f32;
                    let noise = if rate >= 44_100 {
                        0.5 * (t * 12_000.).sin()
                    } else {
                        0.
                    };
                    0.5 * (t * 500.).sin() + noise
                })
                .collect();
            for (i, packet) in wave.chunks(257).enumerate() {
                let ns = 1_000_000_000 + i as u64 * 257 * 1_000_000_000 / u64::from(rate);
                let (first, pcm) = resampler.convert(ns, rate, packet);
                assert!(first.abs_diff(1_000_000_000 + out.len() as u64 * 62_500) <= 1);
                out.extend(pcm);
            }
            assert!(out.len().abs_diff(OUT_HZ) <= HALF * OUT_HZ / rate as usize + 1);
            for (i, value) in out.iter().enumerate().skip(80) {
                let expected = (i as f64 * std::f64::consts::TAU / 32.).sin() * 16384.;
                assert!((expected - f64::from(*value)).abs() < 220.);
            }
            assert_eq!(
                resampler.convert(3_000_000_000, rate, &[0.; 160]).0,
                3_000_000_000
            );
        }
    }

    #[test]
    fn microphone_callbacks_share_one_exact_sample_grid() {
        let mut sampler = Resampler::default();
        let origin = 7_000_000_000;
        let mut next = origin;
        // Realistic microphone packets: three callbacks span exactly 512
        // output samples. No missing, repeated or padded values at the seams.
        for i in 0..375u64 {
            let t = origin + (i * 512 + 2) * 1_000_000_000 / 48_000 - 41_666;
            let (start, samples) = sampler.convert(t, 48_000, &[0.25; 512]);
            assert_eq!(start, next);
            next += samples.len() as u64 * 62_500;
            if i > 0 {
                assert!(samples.iter().all(|s| *s == 8192));
            }
        }
        assert_eq!(next, origin + 63_990 * 62_500);
    }

    #[test]
    fn clock_drift_is_slewed_without_hiding_a_real_gap() {
        for step in [10_665_600u64, 10_667_733] {
            let mut sampler = Resampler::default();
            let mut next = 1_000_000_000;
            for i in 0..1600 {
                let t = 1_000_000_000 + i * step;
                let (first, out) = sampler.convert(t, 48_000, &[0.2; 512]);
                assert_eq!(first, next);
                next += out.len() as u64 * 62_500;
                assert!(next.abs_diff(t + step - 660_000) < 150_000);
            }
            let restart = next + 9_000_000;
            assert_eq!(sampler.convert(restart, 48_000, &[0.2; 512]).0, restart);
        }
    }

    #[test]
    fn native_pcm_interleaved_and_planar() {
        let mut format: AudioStreamBasicDescription = unsafe { std::mem::zeroed() };
        format.mFormatFlags = kAudioFormatFlagIsSignedInteger;
        format.mBitsPerChannel = 16;
        format.mBytesPerFrame = 4;
        let mut mixed = [0.; 2];
        let bytes = [0, 0x40, 0, 0xc0, 0, 0x40, 0, 0x40];
        assert!(mix_plane(&mut mixed, &bytes[..7], 2, &format).is_none());
        mix_plane(&mut mixed, &bytes, 2, &format).unwrap();
        assert_eq!(mixed, [0., 1.]);
        format.mFormatFlags = kAudioFormatFlagIsFloat | kAudioFormatFlagIsNonInterleaved;
        format.mBitsPerChannel = 32;
        let mut mono = [0.; 1];
        for x in [0.5f32, -0.25] {
            mix_plane(&mut mono, &x.to_le_bytes(), 1, &format).unwrap();
        }
        assert_eq!(mono, [0.25]);
    }
}
