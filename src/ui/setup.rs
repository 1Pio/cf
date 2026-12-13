use super::*;
use crate::streams::Access;
use objc2_app_kit::NSWorkspace;

impl State {
    pub(super) fn setup(&mut self) {
        self.access = crate::streams::access();
        self.page = Page::Setup;
    }

    fn activate(&mut self) {
        if self.settings.armed {
            if self.status.starts_with("Error") {
                self.status = "Arming…".into();
                crate::retry_setup();
            }
            return;
        }
        self.change(|p| {
            p.armed = true;
            p.setup_pending = true;
        });
        if self.settings.armed {
            self.status = "Arming…".into();
        }
    }

    pub(super) fn open_privacy(&mut self) {
        let pane = if !self.access.microphone {
            "Privacy_Microphone"
        } else {
            "Privacy_ScreenCapture"
        };
        let link = NSString::from_str(&format!(
            "x-apple.systempreferences:com.apple.preference.security?{pane}"
        ));
        if !NSURL::URLWithString(&link)
            .is_some_and(|url| NSWorkspace::sharedWorkspace().openURL(&url))
        {
            self.notify("Open Privacy & Security in System Settings.");
        }
    }
}

fn requirement(t: Theme, art: El, title: &str, allowed: bool) -> El {
    let state = if allowed {
        icon(&glyphs::CIRCLE_CHECK, 18.)
            .color(rune::oklch(0.67, 0.167, 152.))
            .role("img")
            .label("Allowed")
    } else {
        text("Required").font(sf(12., 415.)).color(t.text_secondary)
    };
    row()
        .h(54.)
        .px(16.)
        .center_y()
        .gap(11.)
        .child(art)
        .child(text(title).font(sf(14., 455.)).color(t.text).grow(1.))
        .child(state)
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    #[default]
    Access,
    Options,
    Ready,
}

#[derive(Default)]
pub(super) struct Welcome {
    pub step: Step,
    pending: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    pub denied: bool,
    back: bool,
}

impl State {
    pub(super) fn begin_setup(&mut self) {
        self.welcome = Welcome::default();
        self.notice = None;
        self.setup();
    }

    fn step(&mut self, step: Step, back: bool) {
        self.pickers = Default::default();
        self.notice = None;
        self.welcome.step = step;
        self.welcome.back = back;
    }

    pub(super) fn poll_access(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let mut changed = false;
        if let Some(rx) = &self.welcome.pending {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return false,
                Ok(Ok(())) => self.welcome.denied = false,
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => self.welcome.denied = true,
            }
            changed = true;
            self.welcome.pending = None;
            if !self.welcome.denied && self.access.microphone && self.access.screen {
                self.step(Step::Options, false);
            }
        }
        changed
    }

    pub(super) fn advance(&mut self) {
        if self.welcome.pending.is_some() {
            return;
        }
        match self.welcome.step {
            Step::Access if self.access.microphone && self.access.screen => {
                self.step(Step::Options, false)
            }
            Step::Access => {
                let (send, recv) = std::sync::mpsc::sync_channel(1);
                self.welcome.pending = Some(recv);
                // The system prompt may be open for a while. Keep the window
                // live and never create capture streams until Activate.
                std::thread::spawn(move || {
                    let result = objc2::rc::autoreleasepool(|_| crate::streams::permissions());
                    let _ = send.send(result);
                });
            }
            Step::Options => self.step(Step::Ready, false),
            Step::Ready => self.activate(),
        }
    }

    pub(super) fn navigate_setup(&mut self) {
        if self.settings.armed {
            self.change(|p| p.armed = false);
            self.step(Step::Access, true);
        } else {
            self.back();
        }
    }

    pub(super) fn back(&mut self) {
        if self.settings.armed || self.welcome.pending.is_some() {
            return;
        }
        match self.welcome.step {
            Step::Ready => self.step(Step::Options, true),
            Step::Options => self.step(Step::Access, true),
            Step::Access => self.page = Page::Library,
        }
    }
}

fn note(t: Theme, label: &str) -> El {
    text(label)
        .font(sf(13., 410.).lh(18.))
        .wrap()
        .align(Align::Center)
        .color(t.text_secondary)
}

fn instruction(t: Theme, shortcut: &[&str], label: &str) -> El {
    row()
        .gap(11.)
        .center_y()
        .h(35.)
        .child(row().w(134.).justify_end().child(keys(shortcut, t)))
        .child(text(label).font(sf(14., 465.)).color(t.text))
}

fn indicators(step: Step, t: Theme) -> El {
    let mut dots = row()
        .h(14.)
        .center()
        .gap(5.)
        .label(format!("Step {} of 3", step as u8 + 1));
    for i in 0..3 {
        let selected = i == step as u8;
        dots = dots.child(
            el().size(if selected { 17. } else { 5. }, 5.)
                .radius(2.5)
                .fill(t.text.alpha(if selected { 0.82 } else { 0.22 }))
                .animate_layout()
                .motion(rune::Spring::new(0.26, 0.02)),
        );
    }
    dots
}

pub(super) fn navigation(s: &State, t: Theme) -> El {
    let (key, caption) = if s.settings.armed {
        ("cancel-setup", "Cancel")
    } else if s.welcome.pending.is_some() {
        return el();
    } else if s.welcome.step == Step::Access {
        ("skip-setup", "Not now")
    } else {
        ("previous", "Back")
    };
    if let Some(button) = controls::action(
        key,
        caption,
        if key == "previous" { 60. } else { 76. },
        29.,
        false,
    ) {
        return button;
    }
    glass(t, 29.)
        .px(13.)
        .key(key)
        .label(caption)
        .child(text(caption).font(sf(12.5, 500.)).color(t.text))
        .on_press(State::navigate_setup)
}

fn options(s: &State, t: Theme, k: &Kit, layer: &mut Vec<El>) -> El {
    let label = "Copy after recording";
    let clipboard =
        controls::toggle("clipboard", label, s.settings.clipboard).unwrap_or_else(|| {
            Switch::new(s.settings.clipboard)
                .label(label)
                .hide_label()
                .on_toggle(|s: &mut State| s.change(|p| p.clipboard = !p.clipboard))
                .build(k)
                .key("clipboard")
        });
    let copy = row()
        .h(54.)
        .center_y()
        .justify_between()
        .child(text(label).font(sf(14., 455.)).color(t.text))
        .child(clipboard);
    col()
        .gap(12.)
        .child(surface(t).px(16.).child(copy))
        .child(storage(s, t, k, layer))
}

pub(super) fn view(
    s: &State,
    t: Theme,
    k: &Kit,
    width: f32,
    height: f32,
    layer: &mut Vec<El>,
) -> El {
    let Access { microphone, screen } = s.access;
    let failed = s.settings.armed && s.status.starts_with("Error");
    let busy = s.welcome.pending.is_some() || (s.settings.armed && !failed);
    let blocked = (failed || s.welcome.denied) && !(microphone && screen);
    let step = s.welcome.step;
    let compact = height < 490.;
    let (page, heading, action, mut content) = match step {
        Step::Access => {
            let permissions = surface(t)
                .child(requirement(
                    t,
                    badge(&glyphs::MIC, 44.),
                    "Microphone",
                    microphone,
                ))
                .child(rule(t).mx(16.))
                .child(requirement(
                    t,
                    badge(&DISPLAY, 253.),
                    "Screen Recording",
                    screen,
                ));
            let message = if blocked && !microphone {
                Some("Allow Microphone in System Settings.")
            } else if blocked {
                Some("Allow Screen Recording, then reopen cƒ if prompted.")
            } else if busy {
                Some("Choose Allow in the macOS prompt.")
            } else {
                None
            };
            (
                "permissions",
                "Set up recording",
                if blocked {
                    "Try again"
                } else if microphone && screen {
                    "Next"
                } else {
                    "Allow access"
                },
                col()
                    .gap(14.)
                    .child(permissions)
                    .children(message.map(|msg| {
                        note(t, msg)
                            .key("permission-note")
                            .live_region(rune::LiveRegion::Polite)
                    })),
            )
        }
        Step::Options => (
            "options",
            "Preferences",
            "Next",
            col().child(options(s, t, k, layer)),
        ),
        Step::Ready => {
            let tips = col()
                .self_center()
                .gap(4.)
                .child(instruction(t, &["control", "F"], "Start or stop"))
                .child(instruction(t, &["control"], "Hold to draw"))
                .child(instruction(t, &["control", "shift", "F"], "Open library"));
            (
                "ready",
                "Ready when you are",
                if failed { "Try again" } else { "Activate" },
                col()
                    .gap(if compact { 10. } else { 22. })
                    .child(tips)
                    .child(note(t, "While active, your mic and displays stay on.")),
            )
        }
    };
    if let Some((message, _)) = &s.notice {
        content = content.child(note(t, message).mt(10.));
    } else if failed && !blocked {
        content = content.child(note(t, s.status.trim_start_matches("Error · ")).mt(10.));
    }
    // Only the body scrolls. The same line box and footer resolve independently
    // of the current step, any permissions prompt and the chosen retention.
    let offset = if s.welcome.back { -14. } else { 14. };
    let inset = ((width - 416.) * 0.5).max(20.);
    let header = row().center().h(40.).key("setup-heading").child(
        text(heading)
            .key(format!("title-{page}"))
            .font(
                sf(if compact { 24. } else { 29. }, 440.)
                    .tracking(-0.45)
                    .lh(36.),
            )
            .color(t.text)
            .transition(swap(offset)),
    );
    let panel = scroll("step-content")
        .px(inset)
        .pt(4.)
        .pb(4.)
        .child(content.key(page).transition(swap(offset)));
    let mut buttons = row().center().gap(10.);
    if blocked {
        buttons = buttons.child(
            controls::action("privacy", "System Settings", 148., 40., false).unwrap_or_else(|| {
                glass(t, 40.)
                    .px(16.)
                    .child(text("System Settings").font(sf(13., 500.)).color(t.text))
                    .key("privacy")
                    .label("System Settings")
                    .on_press(State::open_privacy)
            }),
        );
    }
    let caption = if busy {
        if s.settings.armed {
            "Activating…"
        } else {
            "Waiting for macOS…"
        }
    } else {
        action
    };
    let key = if step == Step::Ready {
        "activate"
    } else {
        "continue"
    };
    let width = if blocked { 140. } else { 194. };
    let primary = controls::action(key, caption, width, 40., busy).unwrap_or_else(|| {
        let button = row()
            .h(40.)
            .w(width)
            .radius(20.)
            .center()
            .press_scale(0.965)
            .key(key)
            .label(caption)
            .child(text(caption).font(sf(15.5, 565.)).color(Color::WHITE))
            .gradient(
                rune::oklch(0.615, 0.194, 254.),
                rune::oklch(0.512, 0.218, 257.),
            )
            .border_gradient(0.7, Color::WHITE.alpha(0.42), Color::WHITE.alpha(0.14));
        if busy {
            button.opacity(0.72).focusable(false)
        } else {
            button
                .focusable(true)
                .default_button()
                .on_press(State::advance)
        }
    });
    col()
        .min_h(0.)
        .grow(1.)
        .pt((height * 0.26 - 72.).clamp(10., 116.))
        .child(header)
        .child(panel.mt(if compact { 12. } else { 26. }))
        .child(indicators(step, t).mb(if compact { 7. } else { 15. }))
        .child(buttons.child(primary))
        .pb(if compact { 16. } else { 36. })
}
