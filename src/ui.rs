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
    tok::{self, Theme},
};
use rune_kit::{Button, ButtonVariant, Kit, Select, SelectOption, SelectState, Switch, glyphs};

use crate::Settings;
use rune::{Align, Color, Icon, icon};

mod backdrop;
mod controls;
mod posters;
mod recordings;
mod style;
use style::*;
mod setup;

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

fn recording_date(id: i64, compact: bool) -> String {
    DateTime::from_timestamp_millis(id)
        .map(|dt| {
            dt.with_timezone(&Local)
                .format(if compact {
                    "%-d %b %Y, %H:%M"
                } else {
                    "%-d %b %Y at %H:%M"
                })
                .to_string()
        })
        .unwrap_or_else(|| stamp(id))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopyResult {
    File(i64),
    Text(i64, bool),
}

#[derive(Default)]
enum Page {
    #[default]
    Library,
    Setup,
    Settings,
    Transcript(i64, String),
}

#[derive(Default)]
struct State {
    native: bool,
    posters: posters::Posters,
    copied: Option<CopyResult>,
    welcome: setup::Welcome,
    total: u64,
    root: PathBuf,
    settings: Settings,
    page: Page,
    access: crate::streams::Access,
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
    fn initial(root: PathBuf) -> Self {
        let settings = Settings::load(&root);
        let first = settings.setup_pending || !root.join("settings.json").is_file();
        let mut welcome = setup::Welcome::default();
        if first && settings.armed {
            welcome.step = setup::Step::Ready;
        }
        Self {
            welcome,
            settings,
            root,
            page: if first { Page::Setup } else { Page::Library },
            access: if first {
                crate::streams::access()
            } else {
                Default::default()
            },
            ..Default::default()
        }
    }
    fn change(&mut self, edit: impl FnOnce(&mut Settings)) {
        let mut next = self.settings.clone();
        if matches!(self.page, Page::Setup) {
            next.setup_pending = true;
        }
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
        self.copied = None;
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
        if self.status != status && status == "Ready · Recording copied" {
            self.notify("Recording copied");
        }
        self.status = status;
        self.model_ready = model_ready;

        if self
            .notice
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed().as_secs() >= 4)
        {
            self.notice = None;
            self.copied = None;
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
                    let total = crate::library::total(&self.root);
                    changed |= self.total != total;
                    self.total = total;
                    self.clips = clips;
                }
                Err(_) => {
                    changed |= !self.scan_error;
                    self.scan_error = true;
                }
            }
        }
        changed |= self.posters.refresh(&self.clips);
        if matches!(self.page, Page::Setup) {
            let access = crate::streams::access();
            changed |= access != self.access;
            self.access = access;
            changed |= self.poll_access();
            if self.settings.armed && self.status.starts_with("Ready") {
                self.change(|p| p.setup_pending = false);
                self.page = Page::Library;
                changed = true;
            }
        }
        changed
    }
}

fn button(label: &str) -> Button {
    Button::new(label).variant(ButtonVariant::Ghost)
}

fn section(label: &str, t: Theme) -> El {
    text(label)
        .font(sf(12., 560.))
        .color(t.text_secondary)
        .ml(4.)
        .mt(13.)
        .mb(7.)
}

fn scroll(key: &str) -> El {
    col()
        .key(key)
        .grow(1.)
        .min_h(0.)
        .scroll(ScrollSpec::default())
        .scroll_fade(rune::ScrollFade::feather(20.))
}

fn top_action(s: &State, t: Theme) -> El {
    match s.page {
        Page::Setup => setup::navigation(s, t),
        Page::Transcript(..) => el(),
        Page::Library => controls::action("settings-button", "Settings", 104., 30., false)
            .unwrap_or_else(|| {
                glass(t, 30.)
                    .px(14.)
                    .gap(6.)
                    .child(icon(&SLIDERS, 16.).color(t.text))
                    .child(text("Settings").font(sf(13., 505.)).color(t.text))
                    .label("Settings")
                    .on_press(|s: &mut State| s.page = Page::Settings)
            })
            .help("Settings (⌘,)")
            .key("navigate"),
        Page::Settings => controls::action("back-button", "Back", 60., 30., false)
            .unwrap_or_else(|| {
                glass(t, 30.)
                    .px(13.)
                    .child(text("Back").font(sf(13., 500.)).color(t.text))
                    .label("Back")
                    .on_press(|s: &mut State| s.page = Page::Library)
            })
            .key("navigate"),
    }
}

impl State {
    fn copy_transcript(&mut self, tx: &mut rune::Tx) {
        if let Page::Transcript(id, body) = &self.page {
            let id = *id;
            tx.copy_then(body.clone(), move |s: &mut State, result, _| {
                let success = result.is_ok();
                s.notify(if success {
                    "Transcript copied"
                } else {
                    "Couldn't copy the transcript."
                });
                s.copied = Some(CopyResult::Text(id, success));
            });
        }
    }
}

fn transcript(s: &State, id: i64, body: &str, t: Theme) -> El {
    let back = controls::action("library-button", "Recordings", 110., 30., false)
        .unwrap_or_else(|| {
            glass(t, 30.)
                .px(12.)
                .gap(5.)
                .child(icon(&glyphs::CHEVRON_LEFT, 15.).color(t.text))
                .child(text("Recordings").font(sf(13., 505.)).color(t.text))
                .label("Recordings")
                .on_press(|s: &mut State| s.page = Page::Library)
        })
        .key("to-recordings");
    let (label, symbol) = match s.copied {
        Some(CopyResult::Text(clip, true)) if clip == id => ("Copied", &glyphs::CHECK),
        Some(CopyResult::Text(clip, false)) if clip == id => ("Copy failed", &glyphs::COPY),
        _ => ("Copy text", &glyphs::COPY),
    };
    let copy = controls::action("copy-text", label, 118., 30., false)
        .unwrap_or_else(|| {
            glass(t, 30.)
                .px(14.)
                .gap(6.)
                .child(icon(symbol, 16.).color(t.text))
                .child(text(label).font(sf(13., 505.)).color(t.text))
                .label(label)
                .on_press_tx(State::copy_transcript)
        })
        .key("copy-text");
    let toolbar = row().center_y().justify_between().child(back).child(copy);
    let content = scroll("transcript")
        .px(18.)
        .pt(22.)
        .pb(22.)
        .gap(19.)
        .child(
            text(format!("Transcript of {}", recording_date(id, false)))
                .key("transcript-title")
                .font(sf(19., 540.).lh(24.).tracking(-0.24))
                .color(t.text)
                .wrap(),
        )
        .child(
            text(body)
                .key("transcript-body")
                .font(sf(15.5, 400.).lh(21.))
                .color(t.text)
                .wrap_anywhere()
                .selectable(true),
        );
    col()
        .key("words")
        .min_h(0.)
        .grow(1.)
        .px(18.)
        .pt(6.)
        .pb(11.)
        .gap(10.)
        .transition(swap(PAGE_TRAVEL))
        .child(toolbar)
        .child(
            surface(t)
                .key("transcript-card")
                .min_h(0.)
                .grow(1.)
                .py(2.)
                .child(content),
        )
}

const LANGUAGES: [(&str, &str); 15] = [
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
];

fn preferences(s: &State, t: Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let setting = |label: &str, control| {
        row()
            .h(36.)
            .center_y()
            .justify_between()
            .child(text(label).font(sf(13., 400.)).color(t.text))
            .child(control)
    };
    let hint = |message: &str| {
        text(message)
            .font(sf(12., 415.).lh(17.))
            .color(t.text_secondary)
            .wrap()
    };
    let switch = |key: &'static str, label: &str, on, edit: fn(&mut Settings)| {
        setting(
            label,
            controls::toggle(key, label, on).unwrap_or_else(|| {
                Switch::new(on)
                    .label(label)
                    .hide_label()
                    .on_toggle(move |s: &mut State| s.change(edit))
                    .build(k)
                    .key(key)
            }),
        )
    };

    let prefs = &s.settings;
    let capture = surface(t)
        .px(14.)
        .pt(2.)
        .pb(3.)
        .child(switch("arm", "Keep capture ready", prefs.armed, |p| {
            p.armed = !p.armed
        }))
        .child(hint("Keeps your mic and displays on for instant recording.").mb(10.))
        .child(rule(t))
        .child(switch(
            "clipboard",
            "Copy file after recording",
            prefs.clipboard,
            |p| p.clipboard = !p.clipboard,
        ));
    let mut speech = surface(t).px(14.).py(3.).child(switch(
        "speech",
        "Transcribe on this Mac",
        prefs.transcribe,
        |p| p.transcribe = !p.transcribe,
    ));
    if prefs.transcribe {
        if !s.model_ready {
            speech = speech.child(
                hint("Speech model missing. Run scripts/setup-speech.sh to install it.").mb(8.),
            );
        }
        speech = speech.child(rule(t)).child(setting(
            "Spoken language",
            controls::menu(
                "language",
                "Spoken language",
                LANGUAGES
                    .iter()
                    .position(|(code, _)| *code == prefs.language)
                    .unwrap_or(0) as isize,
                || {
                    LANGUAGES
                        .iter()
                        .enumerate()
                        .map(|(i, (_, name))| (i as isize, name.to_string()))
                        .collect()
                },
            )
            .unwrap_or_else(|| {
                let options = LANGUAGES.map(|(code, language)| SelectOption::new(code, language));
                Select::options("language", &options)
                    .width(138.)
                    .label("Spoken language")
                    .current(Some(&prefs.language))
                    .open_state(&s.pickers[0], |s: &mut State| &mut s.pickers[0])
                    .on_choose(|s: &mut State, code, _| s.change(|p| p.language = code.to_owned()))
                    .build(k, layer)
            }),
        ));
    }
    let storage = storage(s, t, k, layer);
    controls::viewport(scroll("settings"), true)
        .px(18.)
        .pb(14.)
        .child(section("Recording", t))
        .child(capture)
        .child(section("Transcripts", t))
        .child(speech)
        .child(section("Storage", t))
        .child(storage)
        .child(
            hint("These limits apply to existing files. Expired items move to Trash.")
                .mx(4.)
                .mt(7.),
        )
        .child(
            row().mt(5.).child(
                button("Quit cƒ")
                    .label_with(|font, color| {
                        row()
                            .gap(4.)
                            .center_y()
                            .child(text("Quit").font(font).color(color))
                            .child(icon(&MARK, 16.).color(color))
                    })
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

fn day_choices(days: u32, limit: u32) -> Vec<u32> {
    let mut choices = vec![1, 2, 3, 5, 7, 14, 30, 35, 60, 90, 180, 365, days];
    choices.retain(|&n| n <= limit);
    choices.sort_unstable();
    choices.dedup();
    choices
}
fn day_label(days: u32) -> String {
    if days == 1 {
        "1 day".into()
    } else {
        format!("{days} days")
    }
}

fn storage(s: &State, t: Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let prefs = &s.settings;
    let setup = matches!(s.page, Page::Setup);
    let setting = |label: &str, control| {
        row()
            .h(if setup { 48. } else { 36. })
            .center_y()
            .justify_between()
            .child(
                text(label)
                    .font(if setup { sf(14., 455.) } else { sf(13., 400.) })
                    .color(t.text),
            )
            .child(control)
    };
    let mut storage = surface(t)
        .px(if setup { 16. } else { 14. })
        .py(if setup { 0. } else { 3. });
    for (index, key, label, days, limit) in [
        (1, "video-days", "Keep recordings", prefs.video_days, 90),
        (2, "text-days", "Keep transcripts", prefs.text_days, 365),
    ] {
        if index == 2 {
            storage = storage.child(rule(t));
        }
        storage = storage.child(setting(
            label,
            controls::menu(key, label, days as isize, || {
                day_choices(days, limit)
                    .into_iter()
                    .map(|d| (d as isize, day_label(d)))
                    .collect()
            })
            .unwrap_or_else(|| {
                let durations = day_choices(days, limit)
                    .into_iter()
                    .map(|n| SelectOption::new(n.to_string(), day_label(n)))
                    .collect::<Vec<_>>();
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
                    .build(k, layer)
            }),
        ));
    }
    storage
}

const PAGE_TRAVEL: f32 = 12.;

fn view(s: &State, cx: &mut Cx<State>) -> El {
    controls::finish(render(s, cx))
}

fn render(s: &State, cx: &mut Cx<State>) -> El {
    let (width, height) = cx.window_size();
    let dark = cx.system_dark();
    let mut t = tok::theme(dark);
    let mut k = Kit::neutral(dark);
    let ty = &mut k.ty;
    for face in [
        &mut ty.ui,
        &mut ty.ui_medium,
        &mut ty.ui_compact,
        &mut ty.small,
        &mut ty.small_medium,
        &mut ty.body,
        &mut ty.body_medium,
        &mut ty.text_small,
        &mut ty.text_small_medium,
        &mut ty.text_xsmall,
        &mut ty.text_xsmall_medium,
    ] {
        face.family = SYSTEM;
    }
    if !dark {
        k.c.layer_04 = rune::oklch(0.66, 0.008, 265.);
    }
    t.text = if dark {
        Color::WHITE.alpha(0.963)
    } else {
        rune::oklch(0.198, 0.01, 262.)
    };
    t.text_secondary = t.text.alpha(if cx.system_increased_contrast() {
        0.94
    } else if dark {
        0.69
    } else {
        0.66
    });
    t.card = if dark {
        rune::oklch(0.346, 0.005, 252.)
    } else {
        Color::WHITE
    };
    k.c.bg_icon_button_contrast = accent();
    k.c.submit_fg = Color::WHITE;
    let mut layer = Vec::new();
    cx.tab_into_view();
    cx.focus_into_popovers();
    let welcome = matches!(s.page, Page::Setup);
    // Equal wings keep the wordmark centered as the trailing action changes.
    let bar = row()
        .h(52.)
        .center()
        .window_drag()
        .child(el().w(0.).grow(1.).pl(16.))
        .child(wordmark(t))
        .child(
            row()
                .grow(1.)
                .w(0.)
                .pr(16.)
                .justify_end()
                .center_y()
                .child(top_action(s, t)),
        );
    let mut root = col().key("window").role("window");
    // Headless rendering, the first frame and hosts without native materials.
    if !s.native || cx.system_reduced_transparency() {
        root = if dark {
            root.gradient(
                rune::oklch(0.107, 0.004, 259.),
                rune::oklch(0.319, 0.007, 259.),
            )
        } else {
            root.gradient(Color::WHITE, rune::oklch(0.938, 0.012, 258.))
        };
    }
    root = root.child(bar);
    if welcome {
        return controls::viewport(root, false)
            .child(
                setup::view(s, t, &k, width, height, &mut layer)
                    .key("welcome-panel")
                    .transition(swap(-12.)),
            )
            .children(layer);
    }
    let (name, heading, content) = match &s.page {
        Page::Setup => unreachable!(),
        Page::Library => (
            "collection",
            recordings::total(s, t),
            recordings::view(s, t, dark, width),
        ),
        Page::Settings => (
            "preferences",
            title("Settings", t),
            preferences(s, t, &k, &mut layer),
        ),
        Page::Transcript(id, body) => return root.child(transcript(s, *id, body, t)),
    };
    let library = matches!(s.page, Page::Library);
    let status = s.status.trim();
    let message = status.split(" · ").next().unwrap_or(status);
    let (label, dot) = match message {
        "Ready" if status.ends_with("Synthetic input only") => {
            ("Synthetic input only", tok::accent(4, dark))
        }
        "Ready" => ("Ready", rune::oklch(0.733, 0.182, 151.)),
        "Recording" | "Error" => (message, rune::oklch(0.655, 0.215, 27.)),
        _ if !s.settings.armed => ("Off", t.text_secondary),
        "Paused" => ("Paused", t.text_secondary),
        "Reconnecting" => ("Reconnecting…", tok::accent(3, dark)),
        _ if message.starts_with("Saving") => ("Saving…", tok::accent(3, dark)),
        _ => ("Preparing…", tok::accent(3, dark)),
    };
    let mut head = row()
        .h(35.)
        .center_y()
        .px(22.)
        .gap(7.)
        .child(heading)
        .child(el().grow(1.));
    if !s.settings.armed && library && !s.clips.is_empty() {
        head = head.child(
            plain_action("Set up recording", t)
                .on_press(State::begin_setup)
                .key("setup"),
        );
    }
    let status_view = row()
        .key("status")
        .gap(6.)
        .center_y()
        .help(status)
        .child(el().size(7., 7.).radius(3.5).fill(dot).a11y_hidden())
        .child(
            text(label)
                .font(sf(12., 475.))
                .color(t.text_secondary)
                .live_region(rune::LiveRegion::Polite),
        );
    let page = col()
        .min_h(0.)
        .grow(1.)
        .key(name)
        .transition(swap(if library { -PAGE_TRAVEL } else { PAGE_TRAVEL }))
        .child(head);
    let hint = if let Some((message, _)) = &s.notice {
        row()
            .grow(1.)
            .min_w(0.)
            .center_y()
            .gap(6.)
            .key("notice")
            .transition(swap(-5.))
            .child(
                text(message)
                    .font(sf(13., 400.))
                    .color(t.text)
                    .wrap_anywhere()
                    .max_lines(2)
                    .help(message)
                    .live_region(rune::LiveRegion::Polite),
            )
    } else if status.starts_with("Error") {
        text(status.trim_start_matches("Error · "))
            .key("status-error")
            .font(sf(12., 415.).lh(16.))
            .min_w(0.)
            .grow(1.)
            .wrap_anywhere()
            .max_lines(2)
            .color(t.text)
            .help(status)
            .live_region(rune::LiveRegion::Assertive)
    } else {
        row()
            .center_y()
            .gap(7.)
            .key("shortcut")
            .help("Control + Shift + F opens your recordings")
            .child(keys(&["control", "F"], t))
            .child(
                text("Start / stop")
                    .font(sf(12.5, 465.))
                    .color(t.text_secondary),
            )
    };
    let footer = row()
        .h(58.)
        .gap(12.)
        .center_y()
        .px(20.)
        .justify_between()
        .child(hint)
        .child(status_view);
    root.child(page.child(content))
        .child(footer)
        .children(layer)
}

fn title(label: &str, t: Theme) -> El {
    text(label).font(sf(21., 600.).tracking(-0.4)).color(t.text)
}

pub fn run(root: PathBuf, mut check: Option<PathBuf>) {
    let mut setup = Some(root.clone());
    let app = App::new(AppSpec {
        min_size: Some((420., 400.)),
        on_key: Some(|s: &mut State, event, tx| {
            match event.key {
                Key::Command(',') if !matches!(s.page, Page::Setup) => s.page = Page::Settings,
                Key::Escape
                    if matches!(s.page, Page::Setup)
                        && s.welcome.step != setup::Step::Access
                        && !s.settings.armed =>
                {
                    s.back()
                }
                Key::Escape if matches!(s.page, Page::Setup) => tx.close_window(),
                Key::Escape if !matches!(s.page, Page::Library) => s.page = Page::Library,
                Key::Command('w') | Key::Escape => tx.close_window(),
                _ => return false,
            }
            true
        }),
        ..AppSpec::new(BRAND, (462., 566.), State::default, view)
    })
    .init(move || State::initial(root))
    .args([])
    .accessory()
    .keep_running()
    .release_gpu_when_closed()
    .on_reopen(|_, _, _| {
        crate::shortcuts::reopen();
        true
    })
    .on_close(|s, _| {
        controls::close();
        s.native = false;
        s.posters.clear();
        if let Some(panel) = s.panel.take() {
            panel.close();
        }
    })
    .window_options(rune::WindowOptions {
        transparent: true,
        min_size: Some((420., 400.)),
        ..Default::default()
    })
    .chrome(Chrome {
        traffic_lights: Some((16., 19.)),
        drag_regions: true,
        ..Chrome::DEFAULT
    });
    // An accessory window opens inactive. The explicit library shortcut
    // should bring it forward even when another application has focus.
    let handle = app.handle();
    app.on_ready(move |window| {
        let native = backdrop::install(window, &handle);
        handle.update_if(move |s, _| {
            s.native = native;
            true
        });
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

// Render standalone fixtures without the library, capture service or permission requests.
#[cfg(feature = "snapshots")]
pub fn snapshot(page: &str, theme: &str, path: &str) -> anyhow::Result<()> {
    anyhow::ensure!(
        !std::path::Path::new(path).exists(),
        "Use a new snapshot path"
    );
    let mut state = State {
        status: "Ready · Ctrl+F to record".into(),
        model_ready: true,
        ..Default::default()
    };
    state.settings.armed = true;
    state.page = match page {
        "setup" => {
            state.settings.armed = false;
            state.status = "Capture off".into();
            Page::Setup
        }
        "options" | "ready" => {
            state.settings.armed = false;
            state.welcome.step = if page == "ready" {
                setup::Step::Ready
            } else {
                setup::Step::Options
            };
            state.access = crate::streams::Access {
                microphone: true,
                screen: true,
            };
            Page::Setup
        }
        "denied" => {
            state.settings.armed = false;
            state.welcome.denied = true;
            state.access.microphone = true;
            state.status = "Error · Screen Recording".into();
            Page::Setup
        }
        "library" => {
            state.total = 134;
            let now = crate::library::now_ms() as i64;
            for (i, age) in [0, 240000, 810000, 90_000_000, 94_000_000, 860_000_000]
                .into_iter()
                .enumerate()
            {
                state.clips.insert(
                    now - age,
                    Clip {
                        incomplete: false,
                        video_bytes: (i != 5).then_some(600_000 + i as u64 * 2_304_000),
                        transcript: i != 2,
                    },
                );
            }
            Page::Library
        }
        "settings" => Page::Settings,
        "empty" => Page::Library,
        "transcript" => Page::Transcript(
            crate::library::now_ms() as i64,
            "Keep the current layout, move the button to the left and try a shorter title.".into(),
        ),
        _ => anyhow::bail!("Unknown fixture"),
    };
    App::new(AppSpec::new(BRAND, (462., 566.), State::default, view))
        .init(move || state)
        .args(["--snap", path, "--theme", theme, "--scale", "2"].map(String::from))
        .run();
    Ok(())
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
    fn setup_heading_and_primary_action_stay_in_place() {
        for size in [(420., 400.), (462., 566.), (720., 840.)] {
            for reduce in [false, true] {
                let state = State {
                    page: Page::Setup,
                    access: crate::streams::Access {
                        screen: true,
                        microphone: true,
                    },
                    ..Default::default()
                };
                let mut rt = Runtime::new(state, view, size, Env::new(true, 2.));
                rt.set_system_reduced_motion(reduce);
                rt.set_system_reduced_transparency(reduce);
                rt.frame(0.);
                let title = rt.presented("setup-heading").unwrap().0;
                let button = rt.presented("continue").unwrap().0;
                for key in ["continue", "continue", "previous", "previous"] {
                    click(&mut rt, key);
                    for _ in 0..22 {
                        rt.frame(0.016);
                        let rect = rt.presented("setup-heading").unwrap().0;
                        assert_eq!(title, rect);
                        assert!(rt.find("mascot").is_none());
                        let active = if rt.state.welcome.step == setup::Step::Ready {
                            "activate"
                        } else {
                            "continue"
                        };
                        let current = rt.presented(active).unwrap().0;
                        assert!(
                            (button[1] - current[1]).abs() < 1.,
                            "{button:?} vs {current:?}"
                        );
                    }
                    if rt.state.welcome.step == setup::Step::Options {
                        let body = rt.presented("options").unwrap().0;
                        assert!(
                            body[1] + body[3] < button[1] - 15.,
                            "{body:?} vs {button:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn setup_opens_welcome_without_arming() {
        let mut rt = Runtime::new(State::default(), view, (420., 400.), Env::new(false, 2.));
        rt.frame(0.);
        click(&mut rt, "setup");
        assert!(rt.find("continue").is_some());
        assert!(!rt.state.settings.armed);
        let ([_, top, _, height], _) = rt.presented("continue").unwrap();
        assert!(top > 0. && top + height <= 400., "{top} + {height}");
        click(&mut rt, "skip-setup");
        assert!(rt.find("setup").is_some());
    }

    #[test]
    fn first_run_is_opt_in_and_requires_the_backend_ready_signal() {
        let root = std::env::temp_dir().join(format!(
            "welcome-{}-{}",
            std::process::id(),
            crate::library::now_ms()
        ));
        fs::create_dir(&root).unwrap();
        let state = State::initial(root.clone());
        assert!(matches!(state.page, Page::Setup));
        assert!(!root.join("settings.json").exists());
        let mut rt = Runtime::new(state, view, (462., 566.), Env::new(true, 2.));
        rt.frame(0.);
        rt.state.access = crate::streams::Access {
            microphone: true,
            screen: true,
        };
        click(&mut rt, "continue");
        assert_eq!(rt.state.welcome.step as u8, 1);
        assert!(!rt.state.settings.armed);
        click(&mut rt, "previous");
        click(&mut rt, "continue");
        click(&mut rt, "continue");
        assert!(!rt.state.settings.armed);
        click(&mut rt, "activate");
        let pending = Settings::load(&root);
        assert!(pending.armed && pending.setup_pending);
        assert!(matches!(State::initial(root.clone()).page, Page::Setup));
        crate::status(&root, "Error · Access unavailable");
        rt.state.refresh();
        assert!(matches!(rt.state.page, Page::Setup));
        rt.state.access = Default::default();
        rt.invalidate();
        rt.frame(0.);
        assert!(rt.find("privacy").is_some());
        crate::status(&root, "Ready · Ctrl+F to record");
        rt.state.refresh();
        assert!(matches!(rt.state.page, Page::Library));
        assert!(!Settings::load(&root).setup_pending);
        let mut existing = State::initial(root);
        assert!(matches!(existing.page, Page::Library));
        existing.change(|p| p.armed = false);
        assert!(matches!(State::initial(existing.root).page, Page::Library));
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
    fn list_fade_tracks_hidden_content_at_both_edges() {
        // Use a flat stripe through the library viewport so we can measure
        // the mask independently of clip art, text antialiasing and theme.
        fn sample(count: i32) -> Runtime<i32> {
            let mut runtime = Runtime::new(
                count,
                |&count, _| {
                    recordings::viewport().child(el().h(count as f32 * 65.).fill(Color::WHITE))
                },
                (320., 260.),
                Env::new(true, 1.),
            );
            runtime.frame(0.);
            runtime
        }
        fn edges(rt: &mut Runtime<i32>, dy: f32) -> (u8, u8) {
            rt.wheel(120., 120., dy);
            for _ in 0..60 {
                rt.frame(1. / 60.);
            }
            let pix = rt.capture_subtree_pixels("library").unwrap();
            let (w, h) = pix.size();
            let bytes = pix.rgba();
            let at = |y| bytes[((y * w + w / 2) * 4 + 3) as usize];
            (at(2), at(h - 3))
        }
        let mut rt = sample(12);
        let start = edges(&mut rt, 0.);
        let middle = edges(&mut rt, -150.);
        let end = edges(&mut rt, -1200.);
        let short = edges(&mut sample(4), 0.);

        assert!(start.0 > 245 && start.1 < 35);
        assert!(middle.0 < 35 && middle.1 < 35);
        assert!(end.0 < 35 && end.1 > 245);
        assert!(short.0 > 245 && short.1 > 245);
    }

    #[test]
    fn navigation_and_status_stay_in_their_corners() {
        for (w, h) in [(420., 400.), (462., 566.)] {
            let state = State {
                status: "Error · Screen capture was interrupted.".into(),
                ..State::default()
            };
            let mut rt = Runtime::new(state, view, (w, h), Env::new(true, 1.));
            rt.set_system_reduced_motion(true);
            rt.frame(0.);
            for _ in 0..2 {
                let (x, y) = rt.find("navigate").unwrap();
                assert!(x > w - 90. && y < 52.);
                let ([left, top, ..], _) = rt.presented("status").unwrap();
                assert!(left > w - 100. && top > h - 58.);
                let ([x, _, width, _], _) = rt.presented("status-error").unwrap();
                assert!(x + width < left);
                click(&mut rt, "navigate");
                rt.frame(0.);
            }
            assert!(matches!(rt.state.page, Page::Library));
        }
    }

    #[test]
    fn scrolling_transcript_keeps_actions_visible_and_copies_only_the_body() {
        let body = "Move the blue button to the left.\nChange the title to cƒ.\n".repeat(60);
        let state = State {
            page: Page::Transcript(42, body.clone()),
            ..State::default()
        };
        let mut rt = Runtime::new(state, view, (420., 400.), Env::new(false, 1.));
        let board = rune::clipboard::memory();
        rt.use_clipboard(&board);
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        let back = rt.find("to-recordings").unwrap();
        let copy = rt.find("copy-text").unwrap();
        assert!(back.0 < 120. && copy.0 > 300. && back.1 == copy.1);
        let ([_, top, _, height], _) = rt.presented("transcript-card").unwrap();
        assert!(top > copy.1 && top + height > 380.);
        assert!(rt.find("status").is_none());
        rt.wheel(150., 180., -140.);
        for _ in 0..35 {
            rt.frame(1. / 60.);
        }
        assert!(rt.find("transcript-title").is_none_or(|(_, y)| y < top));
        assert_eq!(rt.find("to-recordings"), Some(back));
        assert_eq!(rt.find("copy-text"), Some(copy));
        click(&mut rt, "copy-text");
        rt.frame(0.);
        assert_eq!(board.text().unwrap().as_str(), body);
        assert!(rt.state.copied == Some(CopyResult::Text(42, true)));
        click(&mut rt, "to-recordings");
        assert!(matches!(rt.state.page, Page::Library));
    }

    #[test]
    fn hovering_any_recording_action_lights_both_ends_of_the_row() {
        let mut state = State::default();
        state.clips.insert(
            88,
            Clip {
                incomplete: false,
                video_bytes: Some(1234),
                transcript: true,
            },
        );
        let mut rt = Runtime::new(state, view, (462., 566.), Env::new(true, 1.));
        rt.frame(0.);
        for target in ["preview-88", "text-88", "copy-88", "navigate"] {
            let (x, y) = rt.find(target).unwrap();
            rt.pointer_move(x, y);
            for _ in 0..24 {
                rt.frame(1. / 60.);
            }
            // Sample inside the rounded fill, just outside the controls.
            let pix = rt.capture_subtree_pixels("clip-88").unwrap();
            let (w, h) = pix.size();
            for x in [2, w - 3] {
                let alpha = pix.rgba()[((h / 2 * w + x) * 4 + 3) as usize];
                assert_eq!(alpha > 6, target != "navigate", "{target} at {x}: {alpha}");
            }
        }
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
