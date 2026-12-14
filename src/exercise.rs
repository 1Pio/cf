//! Synthetic fixtures and a separate, explicit live hardware check.
use crate::{
    codec::Movie,
    focus::{Pointer, paint},
};
use anyhow::{Context, Result, ensure};
use objc2_core_media::{kCMVideoCodecType_H264, kCMVideoCodecType_HEVC};
use std::{path::Path, time::Instant};

pub fn run(path: &Path, seconds: u64, kind: &str) -> Result<()> {
    ensure!(
        !path.exists() && (1..=3600).contains(&seconds),
        "Choose a new output path and 1..3600 seconds"
    );
    let codec = if kind.ends_with("h264") {
        kCMVideoCodecType_H264
    } else {
        kCMVideoCodecType_HEVC
    };
    let (w, h) = (1600, 900);
    let mut movie = None;
    let mut last = None;
    let t = Instant::now();
    let mut first = 0;
    let mut count = 0;
    // One minute cycles through reading, pointer motion and a smooth scroll.
    // Static displays issue only a heartbeat, as on the live path.
    for i in 0..seconds * 30 {
        let ns = i * 1_000_000_000 / 30;
        let cycle = i % 1800;
        let motion = kind.starts_with("motion") || (kind != "still" && (420..570).contains(&cycle));
        let gesture = kind != "still" && (90..300).contains(&cycle);
        let drawing = kind == "pen" && i <= 159;
        let pointer = Pointer {
            x: 0.4
                + if gesture {
                    0.2 * (i as f32 * 0.09).cos()
                } else {
                    0.
                },
            y: 0.4,
            clicks: (i / 120) as u32,
            held: false,
        };
        let pcm = |k: u64| ((k as f64 * 0.091).sin() * 6000.) as i16;
        let audio: Vec<_> = (i * 16000 / 30..(i + 1) * 16000 / 30).map(pcm).collect();
        if drawing || i % 30 == 0 || gesture || motion || cycle == 570 || cycle == 300 {
            let scroll = if motion { i as usize * 11 } else { 0 };
            let buf = paint(w, h, |p, s| {
                for y in 0..h {
                    let row = &mut p[s * y..s * y + w];
                    for (x, q) in row.iter_mut().enumerate() {
                        let j = scroll + y;
                        let line = j / 24;
                        let col = x / 9;
                        let ink = (line * 97 + col * 13) as u32;
                        *q = if (x as i32 - (w as f32 * pointer.x) as i32).abs() < 8
                            && (y as i32 - 360).abs() < 9
                        {
                            0xfffa6530
                        } else if x < 260 {
                            0xff20232a
                        } else if x < 1170
                            && j % 24 < 12
                            && x % 9 < 6
                            && col % 12 != 0
                            && (ink.wrapping_mul(0xb39a451) >> (j % 12 + x % 9) & 1) != 0
                        {
                            0xffe5e9ec
                        } else if x >= 1170 {
                            0xff000000
                                | (((x + j) % 256) as u32) << 16
                                | (((x * 3 + j * 2) % 256) as u32) << 8
                                | (j % 256) as u32
                        } else {
                            0xff14171c
                        };
                    }
                }
            })?;
            if let Some(m) = &mut movie {
                let m: &mut Movie = m;
                if drawing {
                    m.ink = crate::ink::example(ns)
                }
                m.frame(&buf, ns, pointer, drawing)?;
            } else {
                movie = Some(Movie::new(path, &buf, pointer, codec)?);
                first = t.elapsed().as_micros();
            }
            last = Some(buf);
            count += 1;
        }
        movie.as_mut().unwrap().pcm(&audio)?;
    }
    let mut m = movie.unwrap();
    m.frame(
        &last.unwrap(),
        seconds * 1_000_000_000 - 1_000_000,
        Pointer::default(),
        true,
    )?;
    let stats = (m.frames, m.bytes);
    let finish = Instant::now();
    m.finish(seconds * 1_000_000_000)?;
    println!(
        "mode={kind} seconds={seconds} input={count} encoded={} video_bytes={} file_bytes={} first_us={first} finish_us={} wall_ms={}",
        stats.0,
        stats.1,
        path.metadata()?.len(),
        finish.elapsed().as_micros(),
        t.elapsed().as_millis()
    );
    Ok(())
}

/// Explicitly requested, bounded hardware check. No automatic paste, speech
/// checkpoint, account access or networking. Uses the normal capture worker.
pub fn live(root: &Path, app: &objc2_app_kit::NSApplication) -> Result<()> {
    use crate::{
        Settings,
        engine::{self, Command, Notice},
        eyes::{Eyes, Phase},
        shortcuts,
    };
    use std::time::Duration;
    let mut eyes = Eyes::new();
    let mut keys = shortcuts::Keys::new()?;
    let config = Settings {
        clipboard: false,
        transcribe: false,
        armed: true,
        ..Settings::default()
    };
    let mut phase = Phase::Hidden;
    let mut show = shortcuts::cursor_screen();
    let d = engine::arm(root.to_path_buf());
    let began = Instant::now();
    let mut first = None;
    let mut last = None;
    loop {
        ensure!(began.elapsed() < Duration::from_secs(20), "Check timed out");
        objc2::rc::autoreleasepool(|_| crate::pump(app, 0.004));
        if let Ok(notice) = d.rx.try_recv() {
            match notice {
                Notice::Ready => {
                    keys.enable(true)?;
                    show = shortcuts::cursor_screen();
                    let ns = engine::clock();
                    first = Some(ns);
                    phase = Phase::Recording;
                    d.tx.send(Command::Begin {
                        display: show,
                        ns,
                        settings: config.clone(),
                    })
                    .unwrap();
                    println!(
                        "Ready after {} ms. Both shortcuts registered.",
                        began.elapsed().as_millis()
                    );
                }
                Notice::Published(path, issue) => {
                    let now = engine::clock();
                    let stop = last.context("Interrupted")?;
                    println!(
                        "Requested {} us, available after {} us, bytes {}, name {}, status {:?}",
                        (stop - first.unwrap()) / 1000,
                        (now - stop) / 1000,
                        path.metadata()?.len(),
                        path.file_name().unwrap().to_string_lossy(),
                        issue
                    );
                    drop(d);
                    let since = Instant::now();
                    while since.elapsed() < Duration::from_millis(710) {
                        objc2::rc::autoreleasepool(|_| {
                            eyes.tick(
                                show,
                                if issue.is_none() {
                                    Phase::Done
                                } else {
                                    Phase::Error
                                },
                            );
                            app.updateWindows();
                            crate::pump(app, 0.008);
                        });
                    }
                    ensure!(issue.is_none(), "Check incomplete");
                    return Ok(());
                }
                Notice::Failed(reason) | Notice::Declined(reason) => anyhow::bail!("{reason}"),
                Notice::Changed => anyhow::bail!("Hardware changed"),
            }
        }
        let now = engine::clock();
        let manual = keys.events.try_iter().find_map(|a| match a {
            shortcuts::Action::Toggle { ns, .. } => Some(ns),
            _ => None,
        });
        if let Some(start) = first
            && last.is_none()
            && (manual.is_some() || now - start >= 4_000_000_000)
        {
            let ns = manual.unwrap_or(now);
            last = Some(ns);
            d.tx.send(Command::End(ns)).unwrap();
            phase = Phase::Saving;
        }
        objc2::rc::autoreleasepool(|_| {
            eyes.tick(show, phase);
            app.updateWindows();
        });
    }
}

/// Synthetic streams instead of devices. Set by `--rehearse` and by tests.
pub static SYNTHETIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Tests only: another thread feeds a changing screen, so the synthetic
/// stream never reports it unchanged.
pub static MOVING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Tests only: end each synthetic stream after this many milliseconds, the way
/// a display reconfiguration ends a real one. Zero never interrupts.
pub static INTERRUPT_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub fn rehearsal() -> bool {
    SYNTHETIC.load(std::sync::atomic::Ordering::Relaxed)
        || std::env::args()
            .nth(1)
            .is_some_and(|arg| arg == "--rehearse")
}

// A fixed generated surface lets us exercise shortcut timing, host-time audio,
// overlays, MP4 delivery and the library without recording private content.
pub fn surface() -> Result<crate::streams::Frame> {
    frame(&*paint(1280, 720, |pixels, stride| {
        for y in 0..720 {
            for x in 0..1280 {
                pixels[y * stride + x] = if (x / 64 + y / 64) % 2 == 0 {
                    0xff3a4868
                } else {
                    0xff344263
                };
            }
        }
    })?)
}

/// Wraps generated pixels the way a display stream delivers them.
pub fn frame(image: &objc2_core_video::CVPixelBuffer) -> Result<crate::streams::Frame> {
    use objc2_core_foundation::CFRetained;
    use objc2_core_media::*;
    use std::ptr::{NonNull, null, null_mut};
    // The sample retains its pixel buffer and format after creation.
    unsafe {
        let mut format = null();
        ensure!(
            CMVideoFormatDescriptionCreateForImageBuffer(None, image, NonNull::from(&mut format))
                == 0
        );
        let format = CFRetained::from_raw(NonNull::new(format.cast_mut()).context("format")?);
        let mut timing = CMSampleTimingInfo {
            duration: CMTime::new(1, 30),
            presentationTimeStamp: kCMTimeZero,
            decodeTimeStamp: kCMTimeInvalid,
        };
        let mut sample = null_mut();
        ensure!(
            CMSampleBuffer::create_ready_with_image_buffer(
                None,
                image,
                &format,
                NonNull::from(&mut timing),
                NonNull::from(&mut sample)
            ) == 0
        );
        Ok(crate::streams::Frame(CFRetained::from_raw(
            NonNull::new(sample).context("sample")?,
        )))
    }
}
