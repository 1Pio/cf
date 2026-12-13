use super::*;

fn bytes(n: u64) -> String {
    if n < 1_000_000 {
        format!("{} KB", n.div_ceil(1000))
    } else {
        format!("{:.1} MB", n as f64 / 1_000_000.)
    }
}
fn duration(secs: u64) -> String {
    if secs < 3600 {
        format!("{}:{:02}", secs / 60, secs % 60)
    } else {
        format!("{}:{:02}:{:02}", secs / 3600, (secs / 60) % 60, secs % 60)
    }
}

fn thumb(s: &State, id: i64, t: Theme) -> El {
    let mut art = row()
        .size(76., 47.)
        .center()
        .radius(8.)
        .gradient(t.text.alpha(0.12), t.text.alpha(0.045))
        .key(s.posters.key(id))
        .on_visible(move |s: &mut State, on, tx| {
            s.posters.visible(id, on, &s.root, &s.clips);
            tx.live_only();
        });
    if let Some(poster) = s.posters.get(id) {
        art = art.child(
            el().absolute(0., 0.)
                .size(76., 47.)
                .radius(8.)
                .pixels_fit(&poster.pixels, rune::SurfaceFit::Fill)
                .transition(rune::Transition::opacity())
                .key("image"),
        );
    }
    art.child(
        row()
            .center()
            .size(22., 22.)
            .radius(11.)
            .fill(Color::BLACK.alpha(0.46))
            .border(0.5, Color::WHITE.alpha(0.28))
            .child(icon(&PLAY, 13.).color(Color::WHITE)),
    )
    .border(0.6, t.text.alpha(0.1))
}

fn action(t: Theme, glyph: &'static Icon, label: &str) -> El {
    row()
        .size(32., 32.)
        .radius(16.)
        .center()
        .fill(t.text.alpha(0.075))
        .border_gradient(0.6, t.text.alpha(0.11), t.text.alpha(0.035))
        .hover(t.text.alpha(0.09))
        .press(t.text.alpha(0.14))
        .press_scale(0.93)
        .focusable(true)
        .label(label)
        .help(label)
        .child(icon(glyph, 17.).color(t.text.alpha(0.93)))
}

fn entry(s: &State, id: i64, clip: &Clip, t: Theme, compact: bool) -> El {
    let when = recording_date(id, compact);
    let detail = match clip.video_bytes {
        Some(n) if clip.incomplete => format!("Incomplete  ·  {}", bytes(n)),
        Some(n) => match s.posters.get(id).and_then(|p| p.seconds) {
            Some(secs) => format!("{}  ·  {}", duration(secs), bytes(n)),
            None => bytes(n),
        },
        None => "Transcript only".into(),
    };
    // One hover group covers the preview, the gaps and both independent actions.
    let mut item = row()
        .center_y()
        .h(59.)
        .gap(7.)
        .px(6.)
        .radius(12.)
        .fill(Color::TRANSPARENT)
        .group_fill(t.text.alpha(0.065));
    let mut main = row()
        .grow(1.)
        .min_w(0.)
        .center_y()
        .gap(if compact { 10. } else { 13. })
        .radius(10.)
        .py(4.)
        .press_scale(0.99);
    if clip.video_bytes.is_some() {
        main = main
            .child(thumb(s, id, t))
            .key(format!("preview-{id}"))
            .focusable(true)
            .label(format!("Preview {when}, {detail}"))
            .help("Preview with Quick Look")
            .on_press(move |s: &mut State| s.open_video(id));
    } else {
        main = main
            .child(
                row()
                    .size(76., 47.)
                    .center()
                    .radius(8.)
                    .fill(t.text.alpha(0.052))
                    .child(icon(&glyphs::FILE_TEXT, 21.).color(t.text_secondary)),
            )
            .key(format!("read-{id}"))
            .label(format!("Read transcript for {when}"))
            .focusable(true)
            .on_press(move |s: &mut State| s.open_text(id));
    }
    main = main.child(
        col()
            .min_w(0.)
            .grow(1.)
            .gap(4.)
            .child(
                text(when)
                    .font(sf(if compact { 13.5 } else { 14.5 }, 550.).features("'tnum' 1"))
                    .truncate()
                    .color(t.text),
            )
            .child(
                text(detail)
                    .font(sf(12.5, 410.).features("'tnum' 1"))
                    .truncate()
                    .color(t.text_secondary),
            ),
    );
    item = item.child(main);
    if clip.transcript {
        item = item.child(
            action(t, &LINES, "Read transcript")
                .key(format!("text-{id}"))
                .on_press(move |s: &mut State| s.open_text(id)),
        );
    }
    if clip.video_bytes.is_some() {
        let copied = s.copied == Some(CopyResult::File(id));
        let glyph = if copied {
            &glyphs::CHECK
        } else {
            &glyphs::COPY
        };
        item = item.child(
            action(t, glyph, if copied { "Copied" } else { "Copy recording" })
                .key(format!("copy-{id}"))
                .on_press(move |s: &mut State| {
                    let path = s.video_path(id);
                    if path.is_file() && crate::copy_file(&path) {
                        s.notify("Recording copied");
                        s.copied = Some(CopyResult::File(id));
                    } else {
                        s.notify("Couldn't copy the recording.")
                    }
                }),
        );
    }
    col()
        .key(format!("clip-{id}"))
        .h(68.)
        .justify_center()
        .hover_group()
        .child(item)
}

pub(super) fn viewport() -> El {
    scroll("library").scroll_fade(rune::ScrollFade::feather(45.))
}

pub(super) fn view(s: &State, t: Theme, dark: bool, width: f32) -> El {
    if s.clips.is_empty() && !s.scan_error {
        let empty = col()
            .key("empty")
            .grow(1.)
            .center()
            .gap(8.)
            .child(signature(dark))
            .child(
                text(if s.total == 0 {
                    "No recordings yet"
                } else {
                    "No recent recordings"
                })
                .font(sf(21., 560.).tracking(-0.4))
                .color(t.text),
            );
        return if s.settings.armed {
            empty.child(
                text("Press Control + F to record your screen and voice.")
                    .font(sf(13., 400.))
                    .color(t.text_secondary),
            )
        } else {
            empty.child(
                plain_action("Set up recording", t)
                    .on_press(State::begin_setup)
                    .key("setup"),
            )
        };
    }
    let mut list = viewport().px(16.).pb(5.);
    if s.scan_error {
        list = list.child(
            text("Can't read the library. Retrying…")
                .font(sf(13., 400.))
                .color(t.text),
        );
    }
    for (index, (&id, clip)) in s.clips.iter().rev().enumerate() {
        if index > 0 {
            list = list.child(rule(t).mx(6.).key(format!("line-{id}")));
        }
        list = list.child(entry(s, id, clip, t, width < 450.));
    }
    list
}

pub(super) fn total(s: &State, t: Theme) -> El {
    let label = if s.total == 1 {
        "recording"
    } else {
        "recordings"
    };
    let number = text(s.total.to_string())
        .key(format!("count-{}", s.total))
        .font(sf(14., 625.).features("'tnum' 1"))
        .color(t.text)
        .transition(rune::Transition::offset(0., -6.).combined(rune::Transition::opacity()));
    row()
        .gap(4.)
        .center_y()
        .help("All recordings, including those that have expired")
        .child(icon(&LAYERS, 16.).color(t.text_secondary).mr(2.))
        .child(number)
        .child(
            text(format!("{label} in total"))
                .font(sf(13., 460.))
                .color(t.text_secondary),
        )
}
