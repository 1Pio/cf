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

    fn open_privacy(&mut self) {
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

fn requirement(t: Theme, art: El, title: &str, detail: &str, allowed: bool) -> El {
    let state = if allowed {
        row()
            .gap(4.)
            .center_y()
            .child(icon(&glyphs::CIRCLE_CHECK, 16.).color(rune::oklch(0.67, 0.167, 152.)))
            .child(text("Allowed").font(type_::LABEL).color(t.text_secondary))
    } else {
        text("Required").font(type_::LABEL).color(t.text_secondary)
    };
    row()
        .h(58.)
        .px(14.)
        .center_y()
        .gap(11.)
        .child(art)
        .child(
            col()
                .grow(1.)
                .min_w(0.)
                .gap(2.)
                .child(text(title).font(TextStyle::new(13., 590.)).color(t.text))
                .child(
                    text(detail)
                        .font(TextStyle::new(12., 400.))
                        .color(t.text_secondary)
                        .wrap(),
                ),
        )
        .child(state)
}

pub(super) fn view(s: &State, t: Theme, k: &Kit, dark: bool, height: f32) -> El {
    let Access { microphone, screen } = s.access;
    let failed = s.settings.armed && s.status.starts_with("Error");
    let busy = s.settings.armed && !failed;
    let blocked = failed && (!microphone || !screen);
    let action = if busy {
        "Activating…"
    } else if failed {
        "Try again"
    } else {
        "Activate cƒ"
    };
    let message = if let Some((msg, _)) = &s.notice {
        msg.as_str()
    } else if blocked {
        if !microphone {
            "Allow Microphone in System Settings, then try again."
        } else {
            "Allow Screen Recording in System Settings. Reopen cƒ if macOS asks."
        }
    } else if failed {
        s.status.trim_start_matches("Error · ")
    } else if busy && !microphone {
        "Choose Allow in the microphone prompt."
    } else if busy && !screen {
        "Allow screen recording when macOS asks."
    } else if busy {
        "Checking the microphone, displays and shortcut…"
    } else if microphone && screen {
        "Both permissions are ready. Activate to use Control + F."
    } else {
        "Choose Allow when macOS asks for access."
    };
    let mut actions = row().center().gap(10.);
    if blocked {
        actions = actions.child(
            Button::new("System Settings")
                .control_size(ControlSize::Large)
                .on_press(State::open_privacy)
                .build(k)
                .key("privacy"),
        );
    }
    let mut primary = Button::new(action)
        .control_size(ControlSize::Large)
        .variant(if busy {
            ButtonVariant::Loading
        } else {
            ButtonVariant::Submit
        })
        .on_press(State::activate);
    if action == "Activate cƒ" {
        primary = primary.label_with(|_, _| {
            row()
                .center()
                .gap(5.)
                .child(
                    text("Activate")
                        .font(TextStyle::new(14., 590.))
                        .color(Color::WHITE),
                )
                .child(icon(&super::style::MARK, 18.).color(Color::WHITE))
        });
    }
    actions = actions.child(
        primary
            .build(k)
            .key("activate")
            .default_button()
            .radius(11.)
            .min_w(if blocked { 115. } else { 205. })
            .h(38.),
    );
    let note = |msg: &str| {
        text(msg)
            .font(TextStyle::new(12.5, 400.).lh(17.))
            .wrap()
            .align(Align::Center)
            .color(t.text_secondary)
    };
    let compact = height < 485.;
    let mut sheet = scroll("welcome")
        .px(if compact { 20. } else { 30. })
        .pb(if compact { 6. } else { 16. })
        .child(el().grow(1.).min_h(2.));
    if !compact {
        sheet = sheet.child(signature(dark));
    }
    sheet=sheet
        .child(text("Set up recording").font(TextStyle::new(24.,660.).tracking(-0.48)).align(Align::Center).color(t.text).mt(4.))
        .child(row().center().mt(8.).gap(7.)
            .child(text("Press").font(type_::BODY).color(t.text_secondary))
            .child(keys(&["Control","F"],t))
            .child(text("to record your screen and voice.").font(type_::BODY).color(t.text_secondary)))
        .child(surface(t).mt(if compact {11.} else {23.})
            .child(requirement(t,badge(&glyphs::MIC,45.),"Microphone","Your default input for narration",microphone))
            .child(rule(t).mx(14.))
            .child(requirement(t,badge(&DISPLAY,255.),"Screen Recording","The display under your pointer",screen)))
        .child(note(message).key("permission-note").mt(12.).live_region(rune::LiveRegion::Polite))
        .child(el().grow(1.).min_h(if compact {9.} else {18.}))
        .child(actions)
        .child(note("While active, your mic and displays stay on. Only the time between shortcut presses is saved.").mt(13.));
    if s.settings.armed {
        sheet = sheet.child(
            row().center().mt(8.).child(
                button("Cancel")
                    .on_press(|s: &mut State| {
                        s.change(|p| p.armed = false);
                    })
                    .build(k)
                    .key("cancel-setup"),
            ),
        );
    } else {
        sheet = sheet.child(
            row().center().mt(8.).child(
                button("Not now")
                    .on_press(|s: &mut State| s.page = Page::Library)
                    .build(k)
                    .key("skip-setup"),
            ),
        );
    }
    sheet
}
