//! Closing the library releases Rune GPU resources. The event loop remains
//! available for shortcuts, recording and the notch panel.
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    time::{Instant, SystemTime},
};

use chrono::{DateTime, Local};
use objc2::{MainThreadMarker, MainThreadOnly, class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSFloatingWindowLevel, NSPanel, NSView, NSWindowStyleMask,
};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString, NSURL};
use rune::{
    App, AppSpec, Chrome, Cx, El, Key, ScrollSpec, TextStyle, col, el, row, text,
    tok::{self, Theme, type_},
};
use rune_kit::{Button, ButtonVariant, Kit, Select, SelectOption, SelectState, Switch, glyphs};

use crate::Settings;

#[link(name = "QuickLookUI", kind = "framework")]
unsafe extern "C" {}

// QLPreviewView closes with its enclosing window. Hold the panel until
// replaced or dismissed and leave the content view owned by AppKit.
fn preview(path: &Path, title: &str) -> Option<Retained<NSPanel>> {
    let main = MainThreadMarker::new()?;
    let url = NSURL::from_file_path(path)?;
    let frame = NSRect::new(NSPoint::new(0., 0.), NSSize::new(704., 396.));
    let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
        NSPanel::alloc(main),
        frame,
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable,
        NSBackingStoreType::Buffered,
        false,
    );
    // SAFETY: This runs on the main thread. QLPreviewView is an NSView
    // subclass and NSURL implements QLPreviewItem. Rust owns the panel's +1.
    unsafe {
        panel.setReleasedWhenClosed(false);
        let view: objc2::rc::Allocated<NSView> = msg_send![class!(QLPreviewView), alloc];
        let view: Option<Retained<NSView>> = msg_send![view, initWithFrame: frame, style: 0usize];
        let view = view?;
        panel.setContentView(Some(&view));
        let _: () = msg_send![&*view, setPreviewItem: &*url];
    }
    panel.setTitle(&NSString::from_str(title));
    panel.setFloatingPanel(true);
    panel.setLevel(NSFloatingWindowLevel);
    panel.setHidesOnDeactivate(false);
    panel.center();
    panel.makeKeyAndOrderFront(None);
    Some(panel)
}

#[derive(Default, PartialEq)]
struct Clip {
    incomplete: bool,
    video_bytes: Option<u64>,
    transcript: bool,
}

type Library = BTreeMap<i64, Clip>;

fn scan(root: &Path) -> io::Result<Library> {
    let mut clips = Library::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let short = stem.strip_suffix(".incomplete");
        let stem = short.unwrap_or(stem);
        if stem.len() != 13 || !stem.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let Ok(id) = stem.parse::<i64>() else {
            continue;
        };
        if !entry.file_type()?.is_file() {
            continue;
        }
        match path.extension().and_then(|s| s.to_str()) {
            Some("mp4") => {
                let clip = clips.entry(id).or_default();
                clip.video_bytes = Some(entry.metadata()?.len());
                clip.incomplete = short.is_some();
            }
            Some("txt") => clips.entry(id).or_default().transcript = true,
            _ => {}
        }
    }
    Ok(clips)
}

fn stamp(id: i64) -> String {
    DateTime::from_timestamp_millis(id)
        .map(|time| {
            time.with_timezone(&Local)
                .format("%b %-d, %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| id.to_string())
}

#[derive(Default)]
enum Page {
    #[default]
    Library,
    Settings,
    Transcript(i64, String),
}

#[derive(Default)]
struct State {
    root: PathBuf,
    settings: Settings,
    page: Page,
    pickers: [SelectState; 3],
    clips: Library,
    panel: Option<Retained<NSPanel>>,
    status: String,
    model_ready: bool,
    notice: Option<(String, Instant)>,
    scanned: Option<SystemTime>,
    scan_error: bool,
}

impl State {
    fn change(&mut self, edit: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.clone();
        edit(&mut next);
        match next.save(&self.root) {
            Ok(()) => {
                self.settings = next;
                self.notice = None;
            }
            Err(e) => self.notify(format!("Couldn't save settings ({e})")),
        }
    }

    fn notify(&mut self, message: impl Into<String>) {
        self.notice = Some((message.into(), Instant::now()));
    }

    fn video_path(&self, id: i64) -> PathBuf {
        let suffix = if self.clips.get(&id).is_some_and(|c| c.incomplete) {
            "incomplete.mp4"
        } else {
            "mp4"
        };
        self.root.join(format!("{id}.{suffix}"))
    }
    fn open_video(&mut self, id: i64) {
        let path = self.video_path(id);
        if let Some(panel) = self.panel.take() {
            panel.close();
        }
        if path.is_file() {
            self.panel = preview(&path, &stamp(id));
        }
        if self.panel.is_none() {
            self.notify("Quick Look couldn't open the recording.");
        }
    }

    fn open_text(&mut self, id: i64) {
        match fs::read_to_string(self.root.join(format!("{id}.txt"))) {
            Ok(body) => self.page = Page::Transcript(id, body),
            Err(e) => self.notify(format!("Couldn't read the transcript ({e})")),
        }
    }

    fn refresh(&mut self) -> bool {
        let status = fs::read_to_string(self.root.join("status.txt"))
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Waiting for the recorder…".into());
        let model_ready = crate::transcribe::ready(&self.root);
        let mut changed = self.status != status || self.model_ready != model_ready;
        self.status = status;
        self.model_ready = model_ready;

        if self
            .notice
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed().as_secs() >= 4)
        {
            self.notice = None;
            changed = true;
        }
        if self
            .panel
            .as_ref()
            .is_some_and(|p| !p.isVisible() && !p.isMiniaturized())
        {
            self.panel = None;
        }

        // The recorder publishes finished files by rename. Avoid walking
        // months of recordings on every status update.
        let modified = fs::metadata(&self.root).and_then(|m| m.modified()).ok();
        if modified.is_none() || modified != self.scanned || self.scan_error {
            let settings = Settings::load(&self.root);
            changed |= self.settings != settings;
            self.settings = settings;
            match scan(&self.root) {
                Ok(clips) => {
                    changed |= self.scan_error || self.clips != clips;
                    self.scan_error = false;
                    self.scanned = modified;
                    // The speech worker publishes checkpoints while the
                    // recording is still in progress.
                    if let Page::Transcript(id, body) = &mut self.page {
                        if !clips.get(id).is_some_and(|c| c.transcript) {
                            self.page = Page::Library;
                        } else if let Ok(update) =
                            fs::read_to_string(self.root.join(format!("{id}.txt")))
                            && *body != update
                        {
                            *body = update;
                            changed = true;
                        }
                    }
                    self.clips = clips;
                }
                Err(_) => {
                    changed |= !self.scan_error;
                    self.scan_error = true;
                }
            }
        }
        changed
    }
}

fn button(label: &str) -> Button {
    Button::new(label).variant(ButtonVariant::Ghost)
}

fn clip_row(id: i64, clip: &Clip, t: Theme, k: &Kit) -> El {
    let size = match clip.video_bytes {
        Some(_) if clip.incomplete => "Incomplete".into(),
        Some(bytes) if bytes < 1_000_000 => format!("MP4   ·   {} KB", bytes.div_ceil(1000)),
        Some(bytes) => format!("MP4   ·   {:.1} MB", bytes as f64 / 1_000_000.),
        None => "Transcript only".into(),
    };
    let mut item = row()
        .key(format!("clip-{id}"))
        .center_y()
        .h(58.)
        .px(8.)
        .gap(6.)
        .radius(9.)
        .hover(t.hover)
        .child(
            col()
                .grow(1.)
                .gap(3.)
                .child(text(stamp(id)).font(type_::TITLE).color(t.text))
                .child(text(size).font(type_::LABEL).color(t.text_secondary)),
        );
    if clip.transcript {
        item = item.child(
            button("Transcript")
                .on_press(move |s: &mut State| s.open_text(id))
                .build(k)
                .key(format!("text-{id}")),
        );
    }
    if clip.video_bytes.is_some() {
        item = item
            .child(
                button("Preview")
                    .icon(&glyphs::TRIANGLE_RIGHT)
                    .on_press(move |s: &mut State| s.open_video(id))
                    .build(k)
                    .key(format!("preview-{id}")),
            )
            .child(
                Button::new("Copy")
                    .icon(&glyphs::COPY)
                    .help("Copy the MP4 file")
                    .on_press(move |s: &mut State| {
                        let path = s.video_path(id);
                        s.notify(if path.is_file() && crate::copy_file(&path) {
                            "Recording copied"
                        } else {
                            "Couldn't copy the recording."
                        });
                    })
                    .build(k)
                    .key(format!("copy-{id}")),
            );
    }
    item
}

fn library(s: &State, t: Theme, k: &Kit) -> El {
    if s.clips.is_empty() && !s.scan_error {
        let mut empty = col().key("empty").grow(1.).center().gap(9.);
        let mut wave = row().gap(3.).center_y().h(38.).a11y_hidden();
        for height in [5., 12., 21., 14., 30., 19., 9., 16., 5.] {
            wave = wave.child(el().size(3., height).radius(1.5).fill(k.c.bg_accent));
        }
        empty = empty.child(wave).child(
            text("No recordings yet")
                .font(TextStyle::new(16., 600.))
                .color(t.text),
        );
        if s.settings.armed {
            empty.child(
                text("Press Ctrl+F to start and again to save.")
                    .font(type_::BODY)
                    .color(t.text_secondary),
            )
        } else {
            empty.child(
                Button::new("Set up recording")
                    .on_press(|s: &mut State| s.page = Page::Settings)
                    .build(k)
                    .key("setup"),
            )
        }
    } else {
        let mut list = scroll("library").px(10.).py(4.);
        if s.scan_error {
            list = list.child(
                text("Can't read the library. Retrying…")
                    .font(type_::BODY)
                    .color(t.text),
            );
        }
        for (&id, clip) in s.clips.iter().rev() {
            list = list.child(clip_row(id, clip, t, k));
        }
        list
    }
}

fn scroll(key: &str) -> El {
    col()
        .key(key)
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
}

fn transcript(id: i64, body: &str, t: Theme, k: &Kit) -> El {
    col()
        .grow(1.)
        .min_h(0.)
        .px(18.)
        .gap(10.)
        .child(
            row()
                .pt(14.)
                .center_y()
                .justify_between()
                .child(text(stamp(id)).font(type_::TITLE).color(t.text))
                .child(
                    Button::new("Copy text")
                        .icon(&glyphs::COPY)
                        .on_press_tx(|s: &mut State, tx| {
                            if let Page::Transcript(_, body) = &s.page {
                                tx.copy_then(body.clone(), |s: &mut State, result, _| {
                                    s.notify(if result.is_ok() {
                                        "Transcript copied"
                                    } else {
                                        "Couldn't copy the transcript."
                                    });
                                });
                            }
                        })
                        .build(k)
                        .key("copy-text"),
                ),
        )
        .child(
            scroll("transcript").pb(12.).child(
                text(body)
                    .font(type_::BODY.lh(20.))
                    .color(t.text)
                    .wrap_anywhere()
                    .selectable(true),
            ),
        )
}

fn preferences(s: &State, t: Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let setting = |label: &str, control| {
        row()
            .h(34.)
            .center_y()
            .justify_between()
            .child(text(label).font(type_::BODY).color(t.text))
            .child(control)
    };
    let hint = |message: &str| {
        text(message)
            .font(type_::LABEL.lh(17.))
            .color(t.text_secondary)
            .wrap()
    };
    let switch = |key: &str, label: &str, on, edit: fn(&mut Settings)| {
        setting(
            label,
            Switch::new(on)
                .label(label)
                .hide_label()
                .on_toggle(move |s: &mut State| s.change(edit))
                .build(k)
                .key(key),
        )
    };
    let options = [
        ("auto", "Automatic"),
        ("ar", "Arabic"),
        ("nl", "Dutch"),
        ("en", "English"),
        ("fr", "French"),
        ("de", "German"),
        ("el", "Greek"),
        ("it", "Italian"),
        ("ja", "Japanese"),
        ("ko", "Korean"),
        ("zh", "Mandarin"),
        ("pl", "Polish"),
        ("pt", "Portuguese"),
        ("es", "Spanish"),
        ("vi", "Vietnamese"),
    ]
    .map(|(code, language)| SelectOption::new(code, language));

    let prefs = &s.settings;
    let mut pane = scroll("settings").px(18.).py(8.)
        .child(switch("arm", "Keep capture ready", prefs.armed, |p| p.armed = !p.armed))
        .child(hint("While on, the microphone and all displays stay active. The rolling buffer stays in memory until you press Ctrl+F."))
        .child(hint("Hold Ctrl while recording to draw in red."))
        .child(el().h(1.).mt(10.).fill(t.separator))
        .child(switch("clipboard", "Copy file after recording", prefs.clipboard, |p| p.clipboard = !p.clipboard))
        .child(switch("speech", "Transcribe speech on this Mac", prefs.transcribe, |p| p.transcribe = !p.transcribe));
    if prefs.transcribe {
        if !s.model_ready {
            pane = pane.child(hint(
                "Speech model missing. Run scripts/setup-speech.sh to install it.",
            ));
        }
        pane = pane.child(setting(
            "Spoken language",
            Select::options("language", &options)
                .width(138.)
                .label("Spoken language")
                .current(Some(&prefs.language))
                .open_state(&s.pickers[0], |s: &mut State| &mut s.pickers[0])
                .on_choose(|s: &mut State, code, _| s.change(|p| p.language = code.to_owned()))
                .build(k, layer),
        ));
    }
    pane = pane.child(el().h(1.).mt(4.).fill(t.separator));
    for (index, key, label, days, limit) in [
        (1, "video-days", "Keep recordings", prefs.video_days, 90),
        (2, "text-days", "Keep transcripts", prefs.text_days, 365),
    ] {
        let mut choices = vec![1, 2, 3, 5, 7, 14, 30, 35, 60, 90, 180, 365, days];
        choices.sort_unstable();
        choices.dedup();
        let durations = choices
            .into_iter()
            .filter(|&n| n <= limit)
            .map(|n| {
                SelectOption::new(
                    n.to_string(),
                    if n == 1 {
                        "1 day".into()
                    } else {
                        format!("{n} days")
                    },
                )
            })
            .collect::<Vec<_>>();
        pane = pane.child(setting(
            label,
            Select::options(key, &durations)
                .width(138.)
                .label(label)
                .current(Some(&days.to_string()))
                .open_state(&s.pickers[index], move |s: &mut State| {
                    &mut s.pickers[index]
                })
                .on_choose(move |s: &mut State, value, _| {
                    if let Ok(n) = value.parse() {
                        s.change(|p| {
                            if index == 1 {
                                p.video_days = n
                            } else {
                                p.text_days = n
                            }
                        });
                    }
                })
                .build(k, layer),
        ));
    }
    pane.child(hint(
        "Shorter limits apply to existing files. Expired files move to the Trash.",
    ))
    .child(
        row().mt(12.).child(
            button("Quit recorder")
                .on_press_tx(
                    |s: &mut State, tx| match fs::write(s.root.join("quit"), []) {
                        Ok(()) => tx.close_window(),
                        Err(e) => s.notify(format!("Couldn't quit the recorder ({e})")),
                    },
                )
                .build(k)
                .key("quit"),
        ),
    )
}

fn view(s: &State, cx: &mut Cx<State>) -> El {
    let dark = cx.system_dark();
    let t = tok::theme(dark);
    let mut k = Kit::neutral(dark);
    // The neutral kit uses white for both the light off-track and the card.
    if !dark {
        k.c.layer_04 = rune::oklch(0.66, 0.008, 265.);
    }
    let mut layer = Vec::new();
    let (title, content) = match &s.page {
        Page::Library => ("Context Frame", library(s, t, &k)),
        Page::Settings => ("Settings", preferences(s, t, &k, &mut layer)),
        Page::Transcript(id, body) => ("Transcript", transcript(*id, body, t, &k)),
    };
    let nav = if matches!(s.page, Page::Library) {
        button("Settings").on_press(|s: &mut State| s.page = Page::Settings)
    } else {
        button("Library")
            .icon(&glyphs::CHEVRON_LEFT)
            .on_press(|s: &mut State| s.page = Page::Library)
    };
    let bar = row()
        .h(46.)
        .center_y()
        .px(12.)
        .child(el().w(78.).h_full().window_drag())
        .child(
            row()
                .grow(1.)
                .h_full()
                .center()
                .gap(7.)
                .window_drag()
                .child(
                    text("cƒ")
                        .font(TextStyle::new(18., 700.))
                        .color(k.c.bg_accent),
                )
                .child(text(title).font(type_::TITLE).color(t.text)),
        )
        .child(row().w(78.).center().child(nav.build(&k).key("navigate")));
    let dot = match s.status.split(|c: char| !c.is_alphabetic()).next() {
        Some("Ready") => tok::accent(4, dark),
        Some("Saving" | "Arming") => tok::accent(3, dark),
        Some("Recording" | "Error") => rune::oklch(if dark { 0.72 } else { 0.59 }, 0.2, 28.),
        _ => t.text_secondary,
    };
    let status = row()
        .key("status")
        .px(18.)
        .pb(12.)
        .gap(8.)
        .child(el().size(7., 7.).mt(4.).radius(3.5).fill(dot).a11y_hidden())
        .child(
            text(s.status.trim())
                .font(type_::LABEL)
                .color(t.text_secondary)
                .wrap_anywhere()
                .shrink()
                .max_lines(3)
                .help(s.status.trim())
                .live_region(rune::LiveRegion::Polite),
        );
    let shortcut = |keys: &str, action: &str| {
        row()
            .gap(7.)
            .center_y()
            .child(text(keys).font(type_::LABEL).color(t.text))
            .child(text(action).font(type_::LABEL).color(t.text_secondary))
    };
    // Copy feedback occupies the footer so it never moves controls under the pointer.
    let footer = row().h(38.).center_y().px(18.);
    let footer = if let Some((message, _)) = &s.notice {
        footer.child(
            text(message)
                .font(type_::LABEL)
                .color(t.text)
                .wrap_anywhere()
                .max_lines(2)
                .help(message)
                .live_region(rune::LiveRegion::Polite),
        )
    } else {
        footer
            .justify_between()
            .child(shortcut("Ctrl+F", "Start / stop"))
            .child(shortcut("Ctrl+Shift+F", "Open library"))
    };
    col()
        .key("window")
        .role("window")
        .fill(t.bg)
        .child(bar)
        .child(status)
        .child(el().h(1.).fill(t.separator))
        .child(col().grow(1.).min_h(0.).fill(t.card).child(content))
        .child(el().h(1.).fill(t.separator))
        .child(footer)
        .children(layer)
}

pub fn run(root: PathBuf, mut check: Option<PathBuf>) {
    let mut setup = Some(root.clone());
    let app = App::new(AppSpec {
        min_size: Some((420., 350.)),
        on_key: Some(|s: &mut State, event, tx| {
            match event.key {
                Key::Command(',') => s.page = Page::Settings,
                Key::Escape if !matches!(s.page, Page::Library) => s.page = Page::Library,
                Key::Command('w') | Key::Escape => tx.close_window(),
                _ => return false,
            }
            true
        }),
        ..AppSpec::new("Context Frame", (452., 470.), State::default, view)
    })
    .init(move || State {
        settings: Settings::load(&root),
        root,
        ..State::default()
    })
    .args([])
    .accessory()
    .keep_running()
    .release_gpu_when_closed()
    .on_reopen(|_, _, _| {
        crate::shortcuts::reopen();
        true
    })
    .on_close(|s, _| {
        if let Some(panel) = s.panel.take() {
            panel.close();
        }
    })
    .chrome(Chrome {
        traffic_lights: Some((15., 16.)),
        drag_regions: true,
        ..Chrome::DEFAULT
    });
    // An accessory window opens inactive. The explicit library shortcut
    // should bring it forward even when another application has focus.
    let handle = app.handle();
    app.on_ready(move |_| {
        handle.focus();
        if let Some(video) = check.take() {
            setup = None;
            check_windows(&handle, &video);
        }
        if let Some(root) = setup.take() {
            let open = handle.clone();
            let quit = handle.clone();
            let update = handle.clone();
            // Drive refresh from the existing native timer. Shortcut transitions
            // must repaint even if the user never moves over the library.
            let refresh = move |immediately| {
                if immediately || update.is_visible() {
                    update.update_if(|s, _| s.refresh());
                }
            };
            if let Err(e) = crate::service(
                root.clone(),
                move || open.open(),
                move || quit.quit(),
                refresh,
            ) {
                crate::status(&root, &format!("Error · {e}"));
                handle.update_if(|s, _| s.refresh());
            }
        }
    })
    .run();
}

// Real AppKit hosts and a private pasteboard. Does not arm capture.
fn check_windows(handle: &rune::AppHandle<State>, video: &Path) {
    use objc2_app_kit::{
        NSApplicationActivationPolicy, NSPasteboard, NSPasteboardTypeFileURL, NSRunningApplication,
    };
    use std::{thread, time::Duration};
    let board = NSPasteboard::pasteboardWithUniqueName();
    let copied = crate::library::write_file(video, &board);
    let expected = NSURL::from_file_path(video)
        .unwrap()
        .absoluteString()
        .unwrap();
    let verified = copied
        && board
            .stringForType(unsafe { NSPasteboardTypeFileURL })
            .as_deref()
            == Some(&*expected);
    board.clearContents();
    let accessory = NSRunningApplication::currentApplication().activationPolicy()
        == NSApplicationActivationPolicy::Accessory;
    println!("private clipboard URL={verified} accessory={accessory}");
    let mut eyes = crate::eyes::Eyes::new();
    eyes.tick(
        crate::shortcuts::cursor_screen(),
        crate::eyes::Phase::Recording,
    );
    let panel = preview(video, "cƒ preview check").expect("Quick Look");
    println!("preview visible={}", panel.isVisible());
    // Keep both native surfaces alive until the window loop finishes the check.
    thread_local! {static HOSTS:std::cell::RefCell<Option<(crate::eyes::Eyes,Retained<NSPanel>)>>=const{std::cell::RefCell::new(None)};}
    HOSTS.with(|h| *h.borrow_mut() = Some((eyes, panel)));
    let life = handle.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(1));
        let inspect = || objc2::rc::autoreleasepool(|_| crate::streams::check_windows());
        let initial = inspect();
        println!("windows before closing: {initial:?}");
        life.close();
        thread::sleep(Duration::from_millis(500));
        let closed = !life.is_visible();
        life.open();
        thread::sleep(Duration::from_secs(1));
        let reopened = inspect();
        println!(
            "closed={closed}, reopened={}, excluded={reopened:?}",
            life.is_visible()
        );
        let valid = verified
            && accessory
            && closed
            && life.is_visible()
            && initial.is_ok_and(|n| n >= 3)
            && reopened.is_ok_and(|n| n >= 3);
        println!("window check {}", if valid { "passed" } else { "failed" });
        life.quit();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    fn click(runtime: &mut Runtime<State>, key: &str) {
        let (x, y) = runtime.find(key).unwrap_or_else(|| panic!("Missing {key}"));
        runtime.pointer_down(x, y);
        runtime.pointer_up(x, y);
        runtime.frame(0.);
    }

    #[test]
    fn setup_opens_settings_without_arming() {
        let mut rt = Runtime::new(State::default(), view, (420., 350.), Env::new(false, 2.));
        rt.frame(0.);
        click(&mut rt, "setup");
        assert!(rt.find("arm").is_some());
        assert!(!rt.state.settings.armed);
        click(&mut rt, "navigate");
        assert!(rt.find("setup").is_some());
    }

    #[test]
    fn language_picker_opens_and_closes_without_writing_settings() {
        let state = State {
            page: Page::Settings,
            ..State::default()
        };
        let mut rt = Runtime::new(state, view, (452., 470.), Env::new(true, 2.));
        rt.frame(0.);
        click(&mut rt, "language-trigger");
        assert!(rt.state.pickers[0].is_open());
        rt.key(rune::KeyEvent {
            key: Key::Escape,
            mods: rune::Mods::default(),
        });
        rt.frame(0.);
        assert!(!rt.state.pickers[0].is_open());
    }

    #[test]
    fn recent_recordings_scroll_and_expired_video_has_no_media_actions() {
        let mut state = State::default();
        for id in 1..=20 {
            let clip = Clip {
                incomplete: false,
                video_bytes: (id != 19).then_some(4_000_000),
                transcript: true,
            };
            state.clips.insert(id, clip);
        }
        let mut rt = Runtime::new(state, view, (420., 350.), Env::new(true, 2.));
        rt.frame(0.);
        let (_, y) = rt.find("text-20").unwrap();
        assert!(y < rt.find("text-19").unwrap().1);
        assert!(rt.find("preview-20").is_some());
        let ([left, _, width, _], _) = rt.presented("copy-20").unwrap();
        assert!(
            left + width <= 420.,
            "Copy must stay visible at minimum width"
        );
        assert!(rt.find("preview-19").is_none());
        assert!(rt.find("copy-19").is_none());
        rt.wheel(120., 180., -130.);
        for _ in 0..30 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("text-20").is_none_or(|(_, new_y)| new_y < y));
    }
}
