mod codec;
mod engine;
mod exercise;
mod eyes;
mod focus;
mod ink;
mod library;
mod shortcuts;
mod streams;
mod transcribe;
mod ui;
use anyhow::{Context, Result, bail};
use engine::{Command, Notice};
use eyes::Phase;
use library::{Settings, copy_file};
use objc2::rc::autoreleasepool;
use objc2_app_kit::*;
use objc2_foundation::{
    MainThreadMarker, NSDate, NSDefaultRunLoopMode, NSRunLoop, NSRunLoopCommonModes, NSTimer,
};
use shortcuts::Action;
use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

// The library, Quick Look host, notch and pen are one application. The
// ScreenCaptureKit application filter covers even windows opened mid-clip.
thread_local! {static TIMER:RefCell<Option<objc2::rc::Retained<NSTimer>>>=const {RefCell::new(None)};}
static RETRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
fn retry_setup() {
    RETRY.store(true, std::sync::atomic::Ordering::Release);
    wake_main();
}
fn wake_main() {
    TIMER.with(|t| {
        if let Some(timer) = t.borrow().as_ref() {
            timer.setFireDate(&NSDate::distantPast())
        }
    })
}
fn status(root: &Path, label: &str) {
    if let Err(e) = library::atomic(root, "status.txt", label.as_bytes()) {
        eprintln!("Status unavailable: {e}")
    }
}

/// Re-arms after an interruption. A display reconfiguration, screenshot or
/// device swap often ends a stream. That is routine and never needs a person.
/// Repeated failures back off, so a missing device is not hammered.
#[derive(Default)]
struct Recovery {
    failures: u32,
    after: Option<Instant>,
    ready: Option<Instant>,
}
impl Recovery {
    const BACKOFF: [u64; 5] = [1, 2, 5, 15, 60];
    /// Capture that fails again soon after it was ready keeps backing off.
    const STABLE: Duration = Duration::from_secs(60);
    fn ready(&mut self, now: Instant) {
        self.ready = Some(now);
    }
    fn failed(&mut self, now: Instant) {
        if self.ready.take().is_some_and(|t| now - t >= Self::STABLE) {
            self.failures = 0;
        }
        let delay = Self::BACKOFF[(self.failures as usize).min(Self::BACKOFF.len() - 1)];
        self.failures += 1;
        self.after = Some(now + Duration::from_secs(delay));
    }
    fn due(&self, now: Instant) -> bool {
        self.after.is_none_or(|after| now >= after)
    }
    /// After a few misses, the reason is worth showing while retries continue.
    fn persistent(&self) -> bool {
        self.failures >= 3
    }
}

/// Why capture waits for a person instead of retrying on its own.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    /// Microphone or screen access is missing. Rechecked every few seconds.
    Access,
    /// Another app owns the shortcut, or capture was stopped from the system
    /// menu but could not be switched off. Retried from the library.
    Retry,
}

fn service(
    base: PathBuf,
    show: impl Fn() + 'static,
    quit: impl Fn() + 'static,
    refresh: impl Fn(bool) + 'static,
) -> Result<()> {
    let refresh = std::rc::Rc::new(refresh);
    let notify = refresh.clone();
    // Write and repaint only on change. Some labels are asserted every poll.
    let shown = RefCell::new(String::new());
    let status = move |root: &Path, label: &str| {
        if *shown.borrow() != label {
            label.clone_into(&mut shown.borrow_mut());
            crate::status(root, label);
            notify(true);
        }
    };
    let key_check = matches!(
        std::env::args().nth(1).as_deref(),
        Some("--live-keys" | "--live-setup")
    );
    let expires = Instant::now()
        + Duration::from_secs(
            if std::env::args().nth(1).as_deref() == Some("--live-setup") {
                120
            } else {
                45
            },
        );
    let mut began = None;
    let mut stopped = None;
    let mut keys = shortcuts::Keys::new()?;
    let root = &base;
    let mut eyes = eyes::Eyes::new();
    let mut pen = ink::Pen::new();
    let mut active: Option<engine::Driver> = None;
    let mut retiring: Option<engine::Driver> = None;
    let mut phase = Phase::Hidden;
    let mut display = shortcuts::cursor_screen();
    let mut settings = Settings::load(root);
    let mut ready = false;
    let mut animate = Instant::now();

    let mut poll = Instant::now() - Duration::from_secs(1);
    let mut prune = Instant::now();
    // A damaged or unwritable counter must never disable capture or retention.
    if let Err(e) = library::recover(root) {
        eprintln!("Could not recover an interrupted recording: {e}");
    }
    let mut recordings = library::Recordings::open(root)
        .inspect_err(|e| eprintln!("Recording count unavailable: {e}"))
        .ok();
    library::prune(root, &settings)?;
    transcribe::start(root.to_owned());
    status(
        root,
        if settings.armed {
            "Arming…"
        } else {
            "Capture off"
        },
    );
    let mut recovery = Recovery::default();
    let mut held: Option<Hold> = None;
    let mut asked = Instant::now();
    let mut away = None;
    // The monotonic clock stops during system sleep. Wall time does not.
    let mut awake = (Instant::now(), std::time::SystemTime::now());
    let mut stale = false;
    // The person stopped capture from the system menu. It stays off.
    let mut off = false;
    let mut quitting = false;
    let tick = RefCell::new(move |timer: &NSTimer| -> Result<()> {
        let root = &base;
        let exit = autoreleasepool(|_| -> Result<bool> {
            if poll.elapsed() >= Duration::from_millis(300) {
                poll = Instant::now();
                refresh(false);
                let mut next = Settings::load(root);
                if key_check {
                    next.clipboard = false;
                    next.transcribe = false;
                    quitting |= Instant::now() >= expires;
                }
                // A permission check costs milliseconds. Ask only while blocked,
                // every few seconds.
                let granted = || {
                    let access = streams::access();
                    access.microphone && access.screen
                };
                let recheck =
                    held == Some(Hold::Access) && asked.elapsed() >= Duration::from_secs(3);
                if recheck {
                    asked = Instant::now();
                }
                if RETRY.swap(false, std::sync::atomic::Ordering::AcqRel)
                    || next.armed != settings.armed
                    || (recheck && granted())
                {
                    held = None;
                    recovery = Recovery::default();
                }
                stale |= awake.1.elapsed().unwrap_or_default()
                    > awake.0.elapsed() + Duration::from_secs(5);
                awake = (Instant::now(), std::time::SystemTime::now());
                // Streams prepared before system sleep are stale. Prepare new
                // ones now, or after the clip in progress, instead of waiting
                // for them to time out.
                if stale && !matches!(phase, Phase::Recording | Phase::Saving) {
                    stale = false;
                    if let Some(driver) = active.take() {
                        driver.stop();
                        retiring = Some(driver);
                        keys.enable(false)?;
                        ready = false;
                    }
                }
                let resting = streams::away();
                if resting != away {
                    away = resting;
                    recovery = Recovery::default();
                }
                if next.video_days != settings.video_days
                    || next.text_days != settings.text_days
                    || prune.elapsed().as_secs() > 3600
                {
                    if let Some(records) = &mut recordings
                        && let Err(e) = records.flush(root)
                    {
                        eprintln!("Could not save recording count: {e}");
                    }
                    if let Err(e) = library::prune(root, &next) {
                        status(
                            root,
                            &format!("Error · Could not move expired items to Trash ({e})"),
                        )
                    }
                    prune = Instant::now();
                }
                settings = next;
                if root.join("show").exists() {
                    fs::rename(root.join("show"), root.join(".show"))?;
                    show()
                }
                quitting |= root.join("quit").exists();
                let rest = if !settings.armed || quitting {
                    Some("Capture off".to_owned())
                } else {
                    away.map(|why| format!("Paused · {why}"))
                };
                if retiring.as_ref().is_some_and(engine::Driver::stopped) {
                    // A system stop can queue behind the notice that retired it.
                    off |= retiring
                        .take()
                        .is_some_and(|d| d.rx.try_iter().any(|n| matches!(n, Notice::Off)));
                    if let Some(label) = &rest {
                        status(root, label);
                    }
                }
                if let Some(label) = rest {
                    // Locking the screen or turning capture off ends a clip
                    // normally. Its file is finished before streams close.
                    if phase == Phase::Recording
                        && let Some(d) = &active
                    {
                        let _ = d.tx.send(Command::End(engine::clock()));
                        phase = Phase::Saving;
                        status(root, "Saving recording…");
                    }
                    if phase != Phase::Saving {
                        if let Some(driver) = active.take() {
                            driver.stop();
                            retiring = Some(driver);
                            keys.enable(false)?;
                            ready = false;
                            status(root, "Turning capture off…");
                        } else if retiring.is_none() && held.is_none() {
                            status(root, &label);
                        }
                        if quitting && retiring.is_none() {
                            return Ok(true);
                        }
                    }
                } else if active.is_none()
                    && retiring.is_none()
                    && held.is_none()
                    && !off
                    && recovery.due(Instant::now())
                {
                    if recovery.failures == 0 {
                        status(root, "Arming…");
                    }
                    active = Some(engine::arm(root.to_owned()));
                }
            }
            while let Some(notice) = active.as_ref().and_then(|d| d.rx.try_recv().ok()) {
                match notice {
                    Notice::Ready => {
                        if let Err(e) = keys.enable(true) {
                            if let Some(driver) = active.take() {
                                driver.stop();
                                retiring = Some(driver);
                            }
                            held = Some(Hold::Retry);
                            status(root, &format!("Error · {e}"));
                        } else {
                            ready = true;
                            recovery.ready(Instant::now());
                            status(
                                root,
                                if exercise::rehearsal() {
                                    "Ready · Synthetic input only"
                                } else {
                                    "Ready · Ctrl+F to record"
                                },
                            );
                        }
                    }
                    Notice::Failed(error) => {
                        active = None;
                        ready = false;
                        keys.enable(false)?;
                        let access = streams::access();
                        recovery.failed(Instant::now());
                        let blocked = !(access.microphone && access.screen);
                        held = blocked.then_some(Hold::Access);
                        // An interrupted clip reports itself just before this,
                        // when its partial file is saved. Keep that message.
                        let reported = phase == Phase::Error && animate.elapsed().as_secs() < 2;
                        if !reported {
                            if blocked || recovery.persistent() {
                                status(root, &format!("Error · {error}"));
                            } else {
                                status(root, &format!("Reconnecting · {error}"));
                            }
                        }
                        if blocked {
                            phase = Phase::Error;
                            animate = Instant::now();
                            show();
                        } else if !reported {
                            phase = Phase::Hidden;
                        }
                    }
                    Notice::Declined(error) => {
                        phase = Phase::Error;
                        animate = Instant::now();
                        status(root, &format!("Error · {error}"));
                    }
                    // Both end the worker before a clip can start. A shortcut
                    // pressed meanwhile started nothing.
                    Notice::Changed | Notice::Off => {
                        retiring = active.take();
                        ready = false;
                        keys.enable(false)?;
                        if matches!(phase, Phase::Recording | Phase::Saving) {
                            phase = Phase::Hidden;
                        }
                        if matches!(notice, Notice::Off) {
                            off = true;
                        } else {
                            status(root, "Reconnecting · Display or microphone changed");
                        }
                    }
                    Notice::Published(path, warning) => {
                        if key_check && let (Some(start), Some(end)) = (began, stopped) {
                            println!(
                                "Requested {} us, available after {} us, warning={warning:?}",
                                (end - start) / 1000u64,
                                engine::clock().saturating_sub(end) / 1000
                            );
                        }
                        let complete = !path.to_string_lossy().ends_with(".incomplete.mp4");
                        let copied = complete && settings.clipboard && copy_file(&path);
                        if let Some(records) = &mut recordings
                            && let Err(e) = records.published(root, &path)
                        {
                            eprintln!("Could not save recording count: {e}");
                        }
                        let issue = warning.or_else(|| {
                            (settings.clipboard && !copied)
                                .then(|| "Saved, but clipboard unavailable".into())
                        });
                        if let Some(why) = issue {
                            phase = Phase::Error;
                            status(root, &format!("Error · {why}"));
                            show();
                        } else {
                            phase = Phase::Done;
                            status(
                                root,
                                if settings.clipboard {
                                    "Ready · Recording copied"
                                } else {
                                    "Ready · Recording saved"
                                },
                            );
                        }
                        animate = Instant::now();
                    }
                }
            }
            if std::mem::take(&mut off) {
                let mut latest = Settings::load(root);
                latest.armed = false;
                if let Err(e) = latest.save(root) {
                    held = Some(Hold::Retry);
                    status(root, &format!("Error · Capture stopped ({e})"));
                } else {
                    settings = latest;
                    status(root, "Capture off");
                }
            }
            while let Ok(action) = keys.events.try_recv() {
                match action {
                    Action::Library => show(),
                    Action::Toggle { ns, display: id } => {
                        let Some(d) = &active else { continue };
                        if phase == Phase::Recording {
                            stopped = Some(ns);
                            d.tx.send(Command::End(ns))
                                .map_err(|_| anyhow::anyhow!("Capture worker stopped"))?;
                            phase = Phase::Saving;
                            status(root, "Saving recording…");
                        } else if ready && phase != Phase::Saving && settings.armed && !quitting {
                            began = Some(ns);
                            stopped = None;
                            display = id;
                            d.tx.send(Command::Begin {
                                display,
                                ns,
                                settings: settings.clone(),
                            })
                            .map_err(|_| anyhow::anyhow!("Capture worker stopped"))?;
                            phase = Phase::Recording;
                            status(root, "Recording · Ctrl+F to stop");
                            if key_check {
                                std::thread::spawn(|| {
                                    std::thread::sleep(Duration::from_millis(450));
                                    println!(
                                        "Excluded windows during capture: {:?}",
                                        autoreleasepool(|_| streams::check_windows())
                                    );
                                });
                            }
                        }
                        animate = Instant::now();
                    }
                }
            }
            let now = engine::clock();
            if let Some(snapshot) = pen.tick(display, phase == Phase::Recording, now)
                && let Some(d) = &active
            {
                let _ = d.tx.send(Command::Ink(now, snapshot));
            }
            eyes.tick(display, phase);

            Ok(false)
        })?;
        if exit {
            timer.invalidate();
            transcribe::drain();
            status(root, "Off · Recorder quit");
            quit();
        } else if !matches!(phase, Phase::Recording | Phase::Saving)
            && animate.elapsed().as_secs() >= 2
        {
            timer.setFireDate(&NSDate::dateWithTimeIntervalSinceNow(0.25));
        }
        Ok(())
    });
    // The timer runs on the main thread even with all Rune windows closed.
    // A Carbon callback wakes it immediately, so idle polling is four Hz.
    let block = block2::RcBlock::new(move |timer: std::ptr::NonNull<NSTimer>| {
        if let Ok(mut tick) = tick.try_borrow_mut()
            && let Err(e) = tick(unsafe { timer.as_ref() })
        {
            eprintln!("Recorder error: {e}")
        }
    });
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(1. / 120., true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes);
        TIMER.with(|t| *t.borrow_mut() = Some(timer));
    }
    Ok(())
}

fn main() -> Result<()> {
    unsafe {
        libc::umask(0o077);
    }
    let args: Vec<_> = std::env::args().collect();
    #[cfg(feature = "snapshots")]
    if args.get(1).is_some_and(|v| v == "--snapshot") {
        if args.len() != 5 {
            bail!("--snapshot PAGE THEME NEW.png")
        }
        return ui::snapshot(&args[2], &args[3], &args[4]);
    }
    if args.get(1).is_some_and(|v| v == "--exercise") {
        if args.len() != 5 {
            bail!("--exercise NEW.mp4 SECONDS hevc|h264|motion|still")
        }
        return autoreleasepool(|_| {
            exercise::run(&std::path::absolute(&args[2])?, args[3].parse()?, &args[4])
        });
    }
    let first_run = args.get(1).is_some_and(|v| v == "--live-setup");
    let root =
        if first_run || exercise::rehearsal() || args.get(1).is_some_and(|v| v == "--live-keys") {
            let root =
                std::path::absolute(args.get(2).context("Supply a new rehearsal directory")?)?;
            fs::create_dir(&root)?;
            Settings {
                armed: !first_run,
                setup_pending: first_run,
                transcribe: false,
                clipboard: false,
                ..Settings::default()
            }
            .save(&root)?;
            root
        } else {
            PathBuf::from(std::env::var_os("HOME").context("Missing home directory")?)
                .join("Library/Application Support/Context Frame")
        };
    fs::create_dir_all(&root)?;
    if args.get(1).is_some_and(|v| v == "--live-check") {
        let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
        app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        app.finishLaunching();
        let dir = root.join("Hardware Check");
        fs::create_dir_all(&dir)?;
        return autoreleasepool(|_| exercise::live(&dir, &app));
    }
    let lock = fs::File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join("recorder.lock"))?;
    if lock.try_lock().is_err() {
        library::atomic(&root, "show", b"1")?;
        return Ok(());
    }
    for signal in ["quit", "show"] {
        if root.join(signal).exists() {
            fs::rename(root.join(signal), root.join(format!(".{signal}")))?
        }
    }
    let check = if args.get(1).is_some_and(|v| v == "--check-windows") {
        let path = std::path::absolute(args.get(2).context("Supply a local synthetic MP4")?)?;
        anyhow::ensure!(path.is_file(), "Missing video fixture");
        Some(path)
    } else {
        None
    };
    ui::run(root, check);
    Ok(())
}

fn pump(app: &NSApplication, wait: f64) {
    let until = NSDate::dateWithTimeIntervalSinceNow(wait);
    if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
        NSEventMask::Any,
        Some(&until),
        unsafe { NSDefaultRunLoopMode },
        true,
    ) {
        app.sendEvent(&event);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_backs_off_and_shows_only_persistent_failures() {
        let start = Instant::now();
        let mut r = Recovery::default();
        assert!(r.due(start));
        let mut waits = vec![];
        for _ in 0..7 {
            r.failed(start);
            waits.push(r.after.unwrap() - start);
            assert!(!r.due(start));
        }
        let seconds: Vec<_> = waits.iter().map(Duration::as_secs).collect();
        assert_eq!(seconds, [1, 2, 5, 15, 60, 60, 60]);
        assert!(r.due(start + Duration::from_secs(60)));
        assert!(r.persistent());
        let mut once = Recovery::default();
        once.failed(start);
        once.failed(start);
        assert!(!once.persistent());

        // Flapping: ready, then failing again within seconds, keeps backing off.
        let mut flap = Recovery::default();
        for i in 0..4 {
            flap.failed(start);
            flap.ready(start + Duration::from_secs(i));
        }
        flap.failed(start + Duration::from_secs(10));
        assert_eq!(flap.after.unwrap() - start, Duration::from_secs(70));
        // Capture that stayed up starts over at the shortest delay.
        flap.ready(start);
        flap.failed(start + Duration::from_secs(61));
        assert_eq!(flap.after.unwrap() - start, Duration::from_secs(62));
        assert!(!flap.persistent());
    }
}
