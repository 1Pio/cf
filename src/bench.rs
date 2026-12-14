//! End-to-end benchmark: `scripts/verify.sh bench [name]`. Generated screen,
//! ink and tone go through the real capture worker, hardware encoder, MP4
//! writer, speech journal and a private pasteboard. See docs/performance.
use crate::{
    Settings,
    engine::{self, Command, FILTER_NS, Notice, SPANS, clock, span},
    exercise, library,
    streams::{Event, Frame},
};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const SECOND: u64 = 1_000_000_000;
/// Twenty short clips for latency, then one long clip for steady CPU use.
const CLIPS: [u64; 21] = {
    let mut clips = [4; 21];
    clips[20] = 30;
    clips
};
/// CPU is measured from 3 s into the long clip until 3 s before its end.
const SETTLE: u64 = 3;

// A scrolling page: lines of text over a checkerboard, 6 px per frame.
fn screen(shift: usize) -> Frame {
    let image = crate::focus::paint(1280, 720, |px, stride| {
        for y in 0..720 {
            let row = y + shift;
            for x in 0..1280 {
                let text = x > 120 && x < 1000 && row % 18 < 10 && (x / 7 + row / 18 * 13) % 11 > 2;
                px[y * stride + x] = if text {
                    0xffe5e9ec
                } else if (x / 64 + row / 64).is_multiple_of(2) {
                    0xff3a4868
                } else {
                    0xff344263
                };
            }
        }
    })
    .unwrap();
    exercise::frame(&image).unwrap()
}

/// Process CPU time and the CPU time of each live, named thread, in ns.
fn cpu() -> (u64, HashMap<String, u64>) {
    unsafe extern "C" {
        fn mach_port_deallocate(task: libc::mach_port_t, name: libc::mach_port_t) -> i32;
    }
    let ns = |t: libc::timeval| t.tv_sec as u64 * SECOND + t.tv_usec as u64 * 1000;
    let mut threads = HashMap::new();
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, &mut usage), 0);
        #[allow(deprecated)] // The mach2 crate is not worth a dependency here.
        let (task, mut list, mut count) = (libc::mach_task_self(), std::ptr::null_mut(), 0);
        assert_eq!(libc::task_threads(task, &mut list, &mut count), 0);
        for i in 0..count as usize {
            let thread = *list.add(i);
            let mut info: libc::thread_extended_info = std::mem::zeroed();
            let mut size = libc::THREAD_EXTENDED_INFO_COUNT;
            if libc::thread_info(
                thread,
                libc::THREAD_EXTENDED_INFO as _,
                (&raw mut info).cast(),
                &mut size,
            ) == 0
            {
                let name = std::ffi::CStr::from_ptr(info.pth_name.as_ptr());
                *threads
                    .entry(name.to_string_lossy().into_owned())
                    .or_default() += info.pth_user_time + info.pth_system_time;
            }
            mach_port_deallocate(task, thread);
        }
        libc::vm_deallocate(
            task,
            list as _,
            count as usize * size_of::<libc::thread_act_t>(),
        );
        (ns(usage.ru_utime) + ns(usage.ru_stime), threads)
    }
}

fn stats(mut v: Vec<f64>) -> Value {
    v.sort_by(f64::total_cmp);
    let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize];
    let round = |x: f64| (x * 100.).round() / 100.;
    json!({ "median": round(at(0.5)), "p95": round(at(0.95)), "n": v.len() })
}

#[test]
#[ignore = "benchmark; run by scripts/verify.sh bench"]
fn end_to_end() {
    exercise::SYNTHETIC.store(true, Ordering::Relaxed);
    exercise::MOVING.store(true, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("cf-bench-{}", library::now_ms()));
    std::fs::create_dir(&root).unwrap();
    let settings = Settings {
        clipboard: true,
        transcribe: true,
        ..Settings::default()
    };
    let display = objc2_core_graphics::CGMainDisplayID();
    let frames: Vec<_> = (0..45).map(|i| screen(i * 6)).collect();
    let driver = engine::arm(root.clone());
    let next = |d: &engine::Driver| d.rx.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(next(&driver), Notice::Ready));

    // 30 frames per second. Ink is drawn for two of every five seconds.
    let feed = driver.tx.clone();
    let running = Arc::new(AtomicBool::new(true));
    let go = running.clone();
    let feeder = std::thread::Builder::new()
        .name("bench-input".into())
        .spawn(move || {
            let start = clock();
            let mut i = 0u64;
            while go.load(Ordering::Relaxed) {
                let ns = clock();
                let sample = frames[i as usize % frames.len()].clone();
                let _ = feed.send(Command::Media(Event::Video {
                    display,
                    ns,
                    sample,
                }));
                if i % 150 < 60 {
                    let ink = crate::ink::example(i % 150 * SECOND / 30);
                    let _ = feed.send(Command::Ink(ns, ink));
                }
                i += 1;
                let due = start + i * SECOND / 30;
                std::thread::sleep(Duration::from_nanos(due.saturating_sub(clock())));
            }
        })
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));

    let mut sizes = vec![];
    let mut window = None;
    for secs in CLIPS {
        let begin = clock();
        let command = Command::Begin {
            display,
            ns: begin,
            settings: settings.clone(),
        };
        driver.tx.send(command).unwrap();
        if secs > 2 * SETTLE {
            std::thread::sleep(Duration::from_secs(SETTLE));
            let before = (clock(), cpu(), FILTER_NS.load(Ordering::Relaxed));
            std::thread::sleep(Duration::from_secs(secs - 2 * SETTLE));
            let after = (clock(), cpu(), FILTER_NS.load(Ordering::Relaxed));
            window = Some((before, after));
            std::thread::sleep(Duration::from_secs(SETTLE));
        } else {
            std::thread::sleep(Duration::from_secs(secs));
        }
        let end = clock();
        driver.tx.send(Command::End(end)).unwrap();
        let Notice::Published(path, None) = next(&driver) else {
            panic!("A {secs} s clip was not saved cleanly");
        };
        span("stop.notice", end);
        let t = clock();
        let board = objc2_app_kit::NSPasteboard::pasteboardWithUniqueName();
        assert!(library::write_file(&path, &board));
        span("stop.clipboard", t);
        span("stop.total", end);
        let _: () = unsafe { objc2::msg_send![&*board, releaseGlobally] };
        sizes.push((secs, path.metadata().unwrap().len()));
        std::thread::sleep(Duration::from_millis(400));
    }
    running.store(false, Ordering::Relaxed);
    feeder.join().unwrap();
    drop(driver);

    let spans = SPANS.lock().unwrap().clone();
    let ms = |name: &str| -> Vec<f64> {
        spans
            .iter()
            .filter(|s| s.0 == name)
            .map(|s| (s.2 - s.1) as f64 / 1e6)
            .collect()
    };
    let ((t0, (cpu0, threads0), filter0), (t1, (cpu1, threads1), filter1)) = window.unwrap();
    let wall = (t1 - t0) as f64;
    let share = |ns: u64| (ns as f64 / wall * 1000.).round() / 10.;
    let thread = |name: &str| {
        let before = threads0.get(name).copied().unwrap_or(0);
        threads1
            .get(name)
            .map_or(0, |after| after.saturating_sub(before))
    };
    let input = thread("bench-input") + thread("synthetic-input");
    // Named framework threads, for the breakdown. Unnamed ones stay in the total.
    let apple: serde_json::Map<_, _> = threads1
        .keys()
        .filter(|name| name.starts_with("com.apple.") && share(thread(name)) > 0.)
        .map(|name| (name.clone(), json!(share(thread(name)))))
        .collect();
    let filter = filter1 - filter0;
    let worker = thread("capture");
    let journal = thread("speech-journal");
    let cf = cpu1 - cpu0 - input;
    // Every clip records each stop step once, in order.
    let (wait, last, finish) = (ms("stop.wait"), ms("stop.last_frame"), ms("stop.finish"));
    let publish = (ms("stop.notice").iter().enumerate())
        .map(|(i, notice)| (notice - wait[i] - last[i] - finish[i]).max(0.))
        .collect();
    let step = |v: Vec<f64>| stats(v)["median"].clone();
    let kb = |secs: u64| {
        let v = sizes.iter().filter(|s| s.0 == secs);
        stats(v.map(|s| s.1 as f64 / 1e3).collect())["median"].clone()
    };
    let sysctl = |key: &str| {
        let out = std::process::Command::new("/usr/sbin/sysctl")
            .args(["-n", key])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    // Earlier results in docs/performance do not make the measured code dirty.
    let changes = git(&[
        "status",
        "--porcelain",
        "-uno",
        "--",
        ".",
        ":!docs/performance",
    ]);
    let dirty = if changes.is_empty() { "" } else { "-dirty" };
    let commit = git(&["rev-parse", "--short", "HEAD"]) + dirty;
    let name = std::env::var("CF_BENCH_NAME").unwrap_or_else(|_| "current".into());
    let result = json!({
        "name": name,
        "commit": commit,
        "date": chrono::Local::now().format("%Y-%m-%d").to_string(),
        "machine": format!("{}, macOS {}", sysctl("machdep.cpu.brand_string"), sysctl("kern.osproductversion")),
        "cpu_percent_of_one_core": {
            "context_frame": share(cf),
            "focus_filter": share(filter),
            "other_capture_thread": share(worker.saturating_sub(filter)),
            "speech_journal": share(journal),
            "apple_media_and_other_threads": share(cf.saturating_sub(worker + journal)),
            "named_apple_threads": apple,
            "test_input_excluded": share(input),
            "window_seconds": (wall / 1e9 * 10.).round() / 10.,
        },
        "stop_ms": {
            "total": stats(ms("stop.total")),
            "median_steps": {
                "wait_for_last_samples": step(wait),
                "encode_last_frame": step(last),
                "finish_mp4": step(finish),
                "publish": step(publish),
                "pasteboard": step(ms("stop.clipboard")),
            },
        },
        "start_ms": { "total": stats(ms("start")), "open_writer": stats(ms("start.writer")) },
        "clip_kb": { "4s": kb(4), "30s": kb(30) },
    });
    println!("{}", serde_json::to_string_pretty(&result).unwrap());
    if let Ok(dir) = std::env::var("CF_BENCH_DIR") {
        let dir = Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        let text = serde_json::to_string_pretty(&result).unwrap() + "\n";
        std::fs::write(dir.join(format!("{name}.json")), text).unwrap();
        std::fs::write(dir.join("chart.svg"), chart(dir)).unwrap();
    }
}

/// Every result in `dir`, oldest first, as two stacked bar charts.
fn chart(dir: &Path) -> String {
    let mut runs: Vec<Value> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| {
            let path = e.ok()?.path();
            (path.extension()? == "json")
                .then(|| serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok())?
        })
        .collect();
    runs.sort_by_key(|r| (r["name"] != "before", r["name"].to_string()));
    type Part = (&'static str, &'static str, &'static str);
    let cpu: [Part; 3] = [
        ("focus_filter", "Focus filter", "c1"),
        ("other_capture_thread", "Rest of cƒ", "c3"),
        (
            "apple_media_and_other_threads",
            "Apple media frameworks",
            "c2",
        ),
    ];
    let stop: [Part; 5] = [
        ("wait_for_last_samples", "Wait for last samples", "c4"),
        ("encode_last_frame", "Encode last frame", "c5"),
        ("finish_mp4", "Finish MP4", "c6"),
        ("publish", "Publish", "c7"),
        ("pasteboard", "Pasteboard", "c8"),
    ];
    let (w, left, bar) = (720., 150., 24.);
    let mut y = 0.;
    let mut svg = String::new();
    // Bars stack the parts; labels show the recorded total.
    let mut section = |title: &str,
                       parts: &[Part],
                       unit: &str,
                       total: &dyn Fn(&Value) -> f64,
                       value: &dyn Fn(&Value, &str) -> f64| {
        let stacked = |r: &Value| parts.iter().map(|p| value(r, p.0)).sum::<f64>();
        let max = runs
            .iter()
            .map(|r| stacked(r).max(total(r)))
            .fold(1., f64::max);
        let scale = (w - left - 70.) / max;
        y += if y > 0. { 34. } else { 20. };
        svg += &format!(r#"<text x="0" y="{y}" class="h">{title}</text>"#);
        y += 12.;
        let mut x = 0.;
        for (_, label, class) in parts {
            svg += &format!(
                r#"<rect x="{x:.1}" y="{}" width="10" height="10" rx="2" class="{class}"/><text x="{:.1}" y="{}" class="m">{label}</text>"#,
                y + 2.,
                x + 15.,
                y + 11.
            );
            x += 30. + 6.6 * label.len() as f64;
        }
        y += 22.;
        for r in &runs {
            svg += &format!(
                r#"<text x="0" y="{}" class="t">{}</text><text x="0" y="{}" class="m">{}</text>"#,
                y + 11.,
                r["name"].as_str().unwrap_or(""),
                y + 24.,
                r["commit"].as_str().unwrap_or("")
            );
            let mut x = left;
            for (key, label, class) in parts {
                let v = value(r, key);
                let width = (v * scale - 2.).max(0.);
                svg += &format!(
                    r#"<rect x="{x:.1}" y="{y}" width="{width:.1}" height="{bar}" rx="3" class="{class}"><title>{label}: {v:.1}{unit}</title></rect>"#
                );
                x += v * scale;
            }
            svg += &format!(
                r#"<text x="{:.1}" y="{}" class="t">{:.1}{unit}</text>"#,
                x + 6.,
                y + 16.,
                total(r)
            );
            y += bar + 14.;
        }
    };
    let number = |v: &Value| v.as_f64().unwrap_or(0.);
    section(
        "CPU while recording, % of one core",
        &cpu,
        "%",
        &|r| number(&r["cpu_percent_of_one_core"]["context_frame"]),
        &|r, k| number(&r["cpu_percent_of_one_core"][k]),
    );
    section(
        "Stop command to clip on the clipboard, median ms",
        &stop,
        " ms",
        &|r| number(&r["stop_ms"]["total"]["median"]),
        &|r, k| number(&r["stop_ms"]["median_steps"][k]),
    );
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" font-family="-apple-system, BlinkMacSystemFont, 'Segoe UI', sans-serif">
<style>
.h{{font-size:14px;font-weight:600;fill:#1f2328}} .t{{font-size:13px;fill:#1f2328}} .m{{font-size:12px;fill:#656d76}}
.c1{{fill:#257de0}} .c2{{fill:#f47230}} .c3{{fill:#00b894}} .c4{{fill:#f2a600}} .c5{{fill:#ee7fac}} .c6{{fill:#008a17}} .c7{{fill:#6a4ce2}} .c8{{fill:#ec4647}}
@media (prefers-color-scheme: dark) {{
.h,.t{{fill:#e6edf3}} .m{{fill:#9198a1}}
.c1{{fill:#338ced}} .c2{{fill:#e76624}} .c3{{fill:#00a888}} .c4{{fill:#d28e05}} .c5{{fill:#e24d8b}} .c6{{fill:#0aac23}} .c7{{fill:#9887ef}} .c8{{fill:#eb6263}}
}}
</style>
{svg}
</svg>
"##,
        h = y + 4.
    )
}
