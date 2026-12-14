//! Host-time capture coordinator. Only the serial media worker touches the
//! encoder. Device callbacks enqueue immutable samples and return immediately.
use crate::{
    Settings,
    codec::{Encoder, Movie},
    focus::Pointer,
    ink::Ink,
    library,
    streams::{self, Event, Frame},
    transcribe::Journal,
};
use anyhow::{Context, Result, anyhow, ensure};
use objc2::rc::autoreleasepool;
use objc2_core_media::{CMClock, kCMVideoCodecType_HEVC};
use objc2_core_video::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const SAMPLE: u64 = 62_500; // nanoseconds per mono sample
const SECOND: u64 = 1_000_000_000;
/// Timings for `src/bench.rs`. Only test builds record them.
#[cfg(test)]
pub static SPANS: std::sync::Mutex<Vec<(&'static str, u64, u64)>> =
    std::sync::Mutex::new(Vec::new());
pub fn span(name: &'static str, start: u64) {
    #[cfg(test)]
    SPANS.lock().unwrap().push((name, start, clock()));
    #[cfg(not(test))]
    let _ = (name, start);
}
/// The focus filter's CPU time in ns, for `src/bench.rs`.
#[cfg(test)]
pub static FILTER_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Runs the focus filter. Test builds add its CPU time to `FILTER_NS`.
#[cfg(test)]
pub fn filtering<T>(work: impl FnOnce() -> T) -> T {
    let cpu = || {
        let mut t = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) };
        t.tv_sec as u64 * 1_000_000_000 + t.tv_nsec as u64
    };
    let start = cpu();
    let out = work();
    FILTER_NS.fetch_add(cpu() - start, std::sync::atomic::Ordering::Relaxed);
    out
}
#[cfg(not(test))]
pub fn filtering<T>(work: impl FnOnce() -> T) -> T {
    work()
}
pub fn clock() -> u64 {
    unsafe { (CMClock::host_time_clock().time().seconds() * 1e9).round() as u64 }
}

pub enum Command {
    Media(Event),
    Begin {
        display: u32,
        ns: u64,
        settings: Settings,
    },
    Ink(u64, Ink),
    End(u64),
    Shutdown,
}
pub enum Notice {
    Ready,
    Changed,
    Failed(String),
    /// The shortcut could not start a clip. Capture stays armed.
    Declined(String),
    Published(PathBuf, Option<String>),
}
pub struct Driver {
    live: Arc<AtomicBool>,
    worker: std::thread::JoinHandle<()>,
    pub tx: Sender<Command>,
    pub rx: Receiver<Notice>,
}
impl Drop for Driver {
    fn drop(&mut self) {
        self.stop()
    }
}
impl Driver {
    pub fn stopped(&self) -> bool {
        self.worker.is_finished()
    }
    pub fn stop(&self) {
        self.live.store(false, Ordering::Release);
        let _ = self.tx.send(Command::Shutdown);
    }
}
pub fn arm(root: PathBuf) -> Driver {
    let (tx, events) = mpsc::channel();
    let (report, rx) = mpsc::channel();
    let live = Arc::new(AtomicBool::new(true));
    let streaming = live.clone();
    let input = tx.clone();
    let worker = std::thread::Builder::new()
        .name("capture".into())
        .spawn(move || {
            let result = run(streaming, &root, input, events, &report);
            if let Err(err) = result {
                let _ = report.send(Notice::Failed(format!("{err:#}")));
            }
        })
        .expect("Cannot start the capture thread");
    Driver {
        live,
        worker,
        tx,
        rx,
    }
}

#[derive(Default)]
struct Screen {
    samples: VecDeque<(u64, Frame)>,
    covered: u64,
    encoder: Option<Encoder>,
}
impl Screen {
    fn add(&mut self, ns: u64, frame: Frame, stop: Option<u64>) -> Result<()> {
        if self.samples.is_empty() {
            let image = unsafe { frame.0.image_buffer() }.context("Empty screen frame")?;
            self.encoder = Some(Encoder::new(
                CVPixelBufferGetWidth(&image),
                CVPixelBufferGetHeight(&image),
                kCMVideoCodecType_HEVC,
            )?);
        }
        self.covered = self.covered.max(ns);
        self.samples.push_back((ns, frame));
        while self.samples.len() > 3 {
            // While the mic drains, retain the final pre-stop image even
            // when newer frames have arrived on the display queue.
            let pin = stop.is_some_and(|end| self.samples[0].0 < end && self.samples[1].0 >= end);
            self.samples.remove(usize::from(pin));
        }
        Ok(())
    }
    fn at(&self, ns: u64) -> Option<&Frame> {
        self.samples
            .iter()
            .rev()
            .find(|(t, _)| *t <= ns)
            .map(|(_, s)| s)
    }
}

struct Sound {
    ns: u64,
    pcm: Vec<i16>,
}
impl Sound {
    fn end(&self) -> u64 {
        self.ns + self.pcm.len() as u64 * SAMPLE
    }
    fn slice(&self, from: u64, to: u64) -> &[i16] {
        let i = |t: u64| (t.saturating_sub(self.ns).div_ceil(SAMPLE) as usize).min(self.pcm.len());
        &self.pcm[i(from)..i(to.max(from))]
    }
}
struct Session {
    display: u32,
    start: u64,
    end: Option<u64>,
    path: PathBuf,
    movie: Movie,
    speech: Option<Journal>,
    next_audio: u64,
    last_pcm: i16,
    last_picture: u64,
    warned: Option<String>,
    requested: bool,
    ink: VecDeque<(u64, Ink)>,
    audio_covered: u64,
    incomplete: bool,
}
impl Session {
    fn new(
        root: &Path,
        display: u32,
        start: u64,
        screen: &mut Screen,
        s: &Settings,
    ) -> Result<Self> {
        let id = library::now_ms();
        let path = root.join(format!("{id}.partial.mp4"));
        ensure!(
            !root.join(format!("{id}.mp4")).exists() && !path.exists(),
            "Duplicate recording time"
        );
        let source = screen
            .at(start)
            .context("Screen was not ready at the shortcut")?;
        let pixel = unsafe { source.0.image_buffer() }.context("No starting frame")?;
        let encoder = screen.encoder.take().map(Ok).unwrap_or_else(|| {
            Encoder::new(
                CVPixelBufferGetWidth(&pixel),
                CVPixelBufferGetHeight(&pixel),
                kCMVideoCodecType_HEVC,
            )
        })?;
        let mut warned = None;
        let speech = if s.transcribe {
            Journal::new(root, id, &s.language)
                .map_err(|_| warned = Some("Speech checkpoint unavailable".into()))
                .ok()
        } else {
            None
        };
        let t = clock();
        let movie = Movie::begin(&path, &pixel, Pointer::read(display), encoder)?;
        span("start.writer", t);
        Ok(Self {
            display,
            start,
            end: None,
            path,
            movie,
            speech,
            next_audio: start,
            last_pcm: 0,
            last_picture: start,
            warned,
            requested: false,
            ink: VecDeque::new(),
            audio_covered: start,
            incomplete: false,
        })
    }
    fn write(&mut self, pcm: &[i16]) -> Result<()> {
        if let Some(s) = &mut self.speech
            && s.push(pcm).is_err()
        {
            self.speech = None;
            self.warned = Some("Speech checkpoint interrupted".into());
        }
        if let Some(&level) = pcm.last() {
            self.last_pcm = level;
        }
        self.movie.pcm(pcm)?;
        self.next_audio += pcm.len() as u64 * SAMPLE;
        Ok(())
    }
    fn audio(&mut self, buffer: &VecDeque<Sound>, limit: u64) -> Result<()> {
        for packet in buffer {
            // Keep input coverage separate from output sample count. A shortcut
            // usually falls between two microphone samples, including within one packet.
            if packet.end() <= self.audio_covered || packet.ns >= limit {
                continue;
            }
            let gap = packet.ns.saturating_sub(self.next_audio);
            if gap > SAMPLE {
                ensure!(gap < SECOND, "Microphone interrupted");
                if gap > 5_000_000 {
                    self.warned = Some("Microphone gap in recording".into());
                    self.incomplete = true
                }
                self.write(&vec![0; (gap / SAMPLE) as usize])?;
            }
            let from = self
                .audio_covered
                .max(self.next_audio.saturating_sub(SAMPLE / 2));
            let samples = packet.slice(from, limit);
            self.write(samples)?;
            self.audio_covered = packet.end().min(limit);
        }
        Ok(())
    }
    fn picture(&mut self, screen: &Screen, t: u64, force: bool) -> Result<()> {
        if t <= self.last_picture {
            return Ok(());
        }
        let Some(frame) = screen.at(t) else {
            return Ok(());
        };
        let src = unsafe { frame.0.image_buffer() }.context("Missing screen pixels")?;
        let dirty = self.ink.front().is_some_and(|(ns, _)| *ns <= t);
        if dirty && let Some((_, ink)) = self.ink.iter().rev().find(|(ns, _)| *ns <= t) {
            self.movie.ink = ink.clone()
        }
        let before = self.movie.frames;
        self.movie.frame(
            &src,
            t - self.start,
            Pointer::read(self.display),
            force || dirty,
        )?;
        if before != self.movie.frames {
            self.ink.retain(|(ns, _)| *ns > t);
            self.last_picture = t;
        }
        Ok(())
    }
    fn publish(mut self, until: u64) -> Result<Notice> {
        ensure!(until > self.start, "Empty capture");
        // A fractional first sample and clock conversion can leave a short
        // final PCM interval. Hold its last level to the next sample boundary,
        // then trim the presentation to the key time. Never copy later input.
        if !self.incomplete && self.next_audio < until {
            let count = (until - self.next_audio).div_ceil(SAMPLE);
            if count <= 2 {
                self.movie.pcm(&[self.last_pcm; 2][..count as usize])?;
            }
        }
        let t = clock();
        self.movie.finish(until - self.start)?;
        span("stop.finish", t);
        let final_path = self
            .path
            .with_extension("")
            .with_extension(if self.incomplete {
                "incomplete.mp4"
            } else {
                "mp4"
            });
        let size = self.path.metadata()?.len();
        ensure!(size > 0 && !final_path.exists(), "Cannot publish recording");
        std::fs::rename(self.path, &final_path)?;
        if size >= 50_000_000 {
            self.warned = Some("Over 50 MB. Saved locally".into())
        }
        Ok(Notice::Published(final_path, self.warned))
    }
}

/// Finishes a clip. If the writer cannot, its fragments still play.
fn save(clip: Session, end: u64) -> Notice {
    let partial = clip.path.clone();
    autoreleasepool(|_| clip.publish(end))
        .or_else(|e| match library::promote(&partial) {
            Ok(Some(path)) => Ok(Notice::Published(
                path,
                Some("Could not finish the recording. Partial video saved".into()),
            )),
            Ok(None) => Err(e),
            Err(io) => Err(e.context(io)),
        })
        .unwrap_or_else(|e| Notice::Declined(format!("Could not save the recording ({e:#})")))
}

fn run(
    live: Arc<AtomicBool>,
    root: &Path,
    input: Sender<Command>,
    events: Receiver<Command>,
    report: &Sender<Notice>,
) -> Result<()> {
    let streams = streams::open(live, move |e| {
        let _ = input.send(Command::Media(e));
    })
    .map_err(anyhow::Error::msg)?;
    let mut screens: HashMap<_, _> = streams.displays().map(|d| (d, Screen::default())).collect();
    let mut audio: VecDeque<Sound> = VecDeque::new();
    let mut session: Option<Session> = None;
    let mut ready = false;
    let mut poll = Instant::now();
    let began = Instant::now();
    let mut lost = None;
    loop {
        let msg = match events.recv_timeout(Duration::from_millis(25)) {
            Ok(event) => Some(event),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(_) => break,
        };
        let mut quit = matches!(msg, Some(Command::Shutdown));
        let result = autoreleasepool(|_| -> Result<()> {
            match msg {
                Some(Command::Media(Event::Video {
                    display,
                    ns,
                    sample,
                })) => {
                    if let Some(screen) = screens.get_mut(&display) {
                        let stop = session
                            .as_ref()
                            .filter(|s| s.display == display)
                            .and_then(|s| s.end);
                        screen.add(ns, sample, stop)?
                    }
                }
                Some(Command::Media(Event::Audio { ns, pcm })) => {
                    audio.push_back(Sound { ns, pcm });
                    while audio.front().is_some_and(|s| s.end() + 500_000_000 < ns) {
                        audio.pop_front();
                    }
                }
                Some(Command::Media(Event::Idle { display, ns })) => {
                    if let Some(screen) = screens.get_mut(&display) {
                        screen.covered = screen.covered.max(ns);
                    }
                }
                Some(Command::Media(Event::Error(reason))) => return Err(anyhow!("{reason}")),
                Some(Command::Media(Event::Lost { display, reason })) => {
                    screens.remove(&display);
                    if session.as_ref().is_some_and(|s| s.display == display) {
                        return Err(anyhow!("{reason}"));
                    }
                    lost = Some(reason);
                }
                Some(Command::Begin {
                    display,
                    ns,
                    settings,
                }) => {
                    // A clip that cannot start is reported, never fatal to the
                    // prepared streams that the next press will need.
                    let started = (|| {
                        ensure!(ready && session.is_none(), "Capture is not ready");
                        ensure!(
                            audio.front().is_some_and(|s| s.ns <= ns),
                            "Microphone was not ready at the shortcut"
                        );
                        let screen = screens.get_mut(&display).context("Display disconnected")?;
                        Session::new(root, display, ns, screen, &settings)
                    })();
                    match started {
                        Ok(clip) => {
                            span("start", ns);
                            session = Some(clip)
                        }
                        Err(e) => {
                            let _ = report.send(Notice::Declined(format!("{e:#}")));
                        }
                    }
                }
                Some(Command::End(ns)) => {
                    if let Some(s) = &mut session {
                        s.end = Some(ns);
                    }
                }
                Some(Command::Ink(ns, ink)) => {
                    if let Some(s) = &mut session
                        && s.end.is_none()
                        && ns >= s.start
                    {
                        s.ink.push_back((ns, ink));
                    }
                }
                _ => {}
            }
            let now = clock();
            let audio_end = audio.back().map_or(0, Sound::end);
            let fresh = audio_end.abs_diff(now) < 500_000_000;
            // A sleeping secondary display has no picture yet. It becomes
            // recordable with its first frame, so it must not block the others.
            if !ready && fresh && screens.values().any(|d| !d.samples.is_empty()) {
                ready = true;
                let _ = report.send(Notice::Ready);
            }
            ensure!(
                ready || began.elapsed() < Duration::from_secs(8),
                "Timed out waiting for the microphone and displays"
            );
            if let Some(s) = &mut session {
                let screen = &screens[&s.display];
                // Delay commitment, not acquisition. Leave room for a hotkey event
                // queued behind already submitted device callbacks.
                let pressed = crate::shortcuts::LAST_PRESS.load(Ordering::Acquire);
                let cutoff = if pressed > s.start { pressed } else { u64::MAX };
                let commit = s
                    .end
                    .unwrap_or_else(|| now.saturating_sub(45_000_000).min(cutoff));
                s.audio(&audio, commit)?;
                let source = screen
                    .samples
                    .iter()
                    .rev()
                    .find(|(t, _)| *t < commit)
                    .map_or(0, |(t, _)| *t);
                if s.end.is_none() && cutoff == u64::MAX {
                    let redraw = s.ink.front().is_some_and(|(t, _)| *t < commit)
                        && commit > s.last_picture + 31_000_000;
                    if redraw || commit > s.last_picture + 900_000_000 {
                        s.picture(screen, commit - 1, true)?;
                    } else if source > s.last_picture {
                        s.picture(screen, source, false)?;
                    }
                }
                if let Some(end) = s.end {
                    let waited = now.saturating_sub(end);
                    // A stationary display may have no future stream callbacks.
                    // Ask for its confirmation immediately when already idle.
                    let idle = end.saturating_sub(screen.covered) > 55_000_000;
                    if screen.covered < end && !s.requested && (idle || waited > 55_000_000) {
                        streams.confirm(s.display, end);
                        s.requested = true;
                    }
                    let covered =
                        screen.covered >= end && audio_end >= end && s.audio_covered >= end;
                    if covered || waited > 1_500_000_000 {
                        if !covered {
                            s.incomplete = true;
                            s.warned =
                                Some("Saved, but the last samples could not be confirmed".into())
                        }
                        // Commit only the last image at/before the stop. A later
                        // image can confirm coverage but never becomes visible.
                        let tail = if s.ink.front().is_some_and(|(ns, _)| *ns < end) {
                            end.saturating_sub(100_000)
                        } else {
                            source
                        };
                        span("stop.wait", end);
                        let t = clock();
                        if tail > s.last_picture && end - tail >= 20_000 {
                            s.picture(screen, tail, true)?;
                            if s.last_picture < tail {
                                s.incomplete = true;
                                s.warned = Some("Final frame unavailable".into())
                            }
                        }
                        let display = s.display;
                        let clip = session.take().unwrap();
                        span("stop.last_frame", t);
                        let _ = report.send(save(clip, end));
                        if let Some(screen) = screens.get_mut(&display)
                            && let Some((_, last)) = screen.samples.back()
                        {
                            let image =
                                unsafe { last.0.image_buffer() }.context("Screen unavailable")?;
                            screen.encoder = Some(Encoder::new(
                                CVPixelBufferGetWidth(&image),
                                CVPixelBufferGetHeight(&image),
                                kCMVideoCodecType_HEVC,
                            )?);
                        }
                    }
                }
            }
            // Another display's stream stopped during a clip. Rebuild after it.
            if session.is_none()
                && let Some(reason) = lost.take()
            {
                return Err(anyhow!("{reason}"));
            }
            if poll.elapsed() >= Duration::from_millis(750) {
                poll = Instant::now();
                ensure!(!ready || fresh, "Microphone stopped delivering audio");
                // A new default microphone or an unrelated display must not cut
                // a clip short. Prepare the new topology after it is saved.
                if session.is_none() && streams.changed() {
                    let _ = report.send(Notice::Changed);
                    quit = true;
                }
            }
            Ok(())
        });
        if result.is_err() || quit {
            if let Some(mut clip) = session.take() {
                clip.incomplete = true;
                clip.warned = Some("Recording interrupted. Partial video saved".into());
                let end = clip.next_audio.max(clip.last_picture + 1_000_000);
                let _ = report.send(save(clip, end));
            }
            return result;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fractional_audio_boundaries_do_not_need_an_extra_packet() {
        let packet = Sound {
            ns: SECOND,
            pcm: (0..160).collect(),
        };
        let start = SECOND + 9 * SAMPLE / 10;
        let end = SECOND + 5 * SAMPLE + 95 * SAMPLE / 100;
        assert_eq!(packet.slice(start, end), [1, 2, 3, 4, 5]);
        assert!(start + 5 * SAMPLE < end);
        assert!(packet.end() >= end);
        let split = SECOND + 3 * SAMPLE + 1;
        let mut both = packet.slice(start, split).to_vec();
        both.extend(packet.slice(split, end));
        assert_eq!(both, packet.slice(start, end));
    }
    /// Synthetic streams and the hardware encoder. No device or screen access.
    #[test]
    #[ignore = "needs a hardware HEVC encoder; run by scripts/verify.sh"]
    fn interrupted_streams_save_what_was_recorded() {
        use crate::exercise::{INTERRUPT_MS, SYNTHETIC};
        SYNTHETIC.store(true, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("cf-recover-{}", library::now_ms()));
        std::fs::create_dir(&root).unwrap();
        let settings = Settings {
            clipboard: false,
            transcribe: false,
            ..Settings::default()
        };
        let next = |d: &Driver| d.rx.recv_timeout(Duration::from_secs(8)).unwrap();
        let display = objc2_core_graphics::CGMainDisplayID();
        let record = || {
            let driver = arm(root.clone());
            assert!(matches!(next(&driver), Notice::Ready));
            let begin = Command::Begin {
                display,
                ns: clock(),
                settings: settings.clone(),
            };
            driver.tx.send(begin).unwrap();
            std::thread::sleep(Duration::from_millis(600));
            driver
        };
        let media = |d: &Driver, event| d.tx.send(Command::Media(event)).unwrap();
        let partial = |d: &Driver| {
            let Notice::Published(path, Some(warning)) = next(d) else {
                panic!("expected the partial clip first");
            };
            assert!(warning.contains("interrupted"), "{warning}");
            assert!(path.to_string_lossy().ends_with(".incomplete.mp4"));
            let movie = std::fs::read(&path).unwrap();
            assert!(movie.len() > 1000 && movie.windows(4).any(|w| w == b"moov"));
        };

        // Another display's stream stops. The clip finishes normally first.
        let driver = record();
        let reason = || "Display removed".to_owned();
        media(
            &driver,
            Event::Lost {
                display: !display,
                reason: reason(),
            },
        );
        std::thread::sleep(Duration::from_millis(300));
        driver.tx.send(Command::End(clock())).unwrap();
        let Notice::Published(path, None) = next(&driver) else {
            panic!("expected a complete clip");
        };
        assert!(!path.to_string_lossy().contains("incomplete"));
        assert!(matches!(next(&driver), Notice::Failed(r) if r == reason()));

        // The clip's own display stops.
        let driver = record();
        media(
            &driver,
            Event::Lost {
                display,
                reason: reason(),
            },
        );
        partial(&driver);
        assert!(matches!(next(&driver), Notice::Failed(r) if r == reason()));

        // A stream stops on its own, again and again.
        INTERRUPT_MS.store(2_500, Ordering::Relaxed);
        for _ in 0..2 {
            let driver = record();
            partial(&driver);
            let Notice::Failed(reason) = next(&driver) else {
                panic!("expected the stream failure");
            };
            assert_eq!(reason, "Screen capture stopped.");
        }
    }

    #[test]
    fn shortcut_cuts_inside_audio_packets() {
        let sound = Sound {
            ns: SECOND,
            pcm: (0..200).collect(),
        };
        assert_eq!(
            sound.slice(SECOND + 2 * SAMPLE + 1, SECOND + 6 * SAMPLE + 1),
            [3, 4, 5, 6]
        );
        assert!(sound.slice(0, SECOND).is_empty());
        assert_eq!(sound.slice(SECOND - 1, SECOND + 1), [0]);
    }
}
