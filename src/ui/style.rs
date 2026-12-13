//! A small shared set of materials and marks for the Rune window.
use super::*;

pub(super) const SYSTEM: tok::Family = tok::Family::Named("System Font");
pub(super) fn sf(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).family(SYSTEM)
}
pub(super) const BRAND: &str = "cƒ";

// The hairline serif mark keeps the hook of U+0192 at small sizes.
pub(super) static MARK: Icon = Icon {
    name: BRAND,
    view: 40.,
    body: r#"<path fill="currentColor" d="M18 26c-1.5 2.9-4.2 4.6-7.7 4.6C5.1 30.6 2 26.9 2 21.9c0-5.6 3.6-9.6 9.1-9.6 3.8 0 6.5 2.1 6.5 4.3 0 1-.7 1.8-1.8 1.8-1.3 0-1.9-.9-2-2.1-.2-1.7-1.3-2.6-3-2.6-3.3 0-5.6 3.2-5.6 7.6 0 4.8 2.6 7.6 6.2 7.6 2.3 0 4.1-1.4 5.4-3.5zM20.7 14.9l.3-1.6 4.3-.4.4-2.1C26.6 5.4 29.6 2 34 2c2.6 0 4.2 1.3 4.2 2.8 0 1.1-.7 1.8-1.8 1.8-2.2 0-1.6-3.2-3.5-3.2-2.2 0-3.4 2.1-4.2 7.3l-.3 2.2h5.4l-.3 2h-5.4l-2.2 14.2c-.9 5.5-3.6 8.8-7.8 8.8-2.4 0-4.2-1.3-4.2-2.8 0-1 .7-1.8 1.7-1.8 2.1 0 1.6 3.1 3.5 3.1 2.2 0 3-2.4 3.8-7.8l2.1-13.7z"/>"#,
};
pub(super) static LAYERS: Icon = Icon {
    name: "recordings",
    view: 20.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" d="M10 2 18 6.1 10 10.2 2 6.1Z M2 10l8 4.1 8-4.1M2 13.9l8 4.1 8-4.1"/>"#,
};
pub(super) static LINES: Icon = Icon {
    name: "transcript",
    view: 20.,
    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M3 4.4H17M3 8.2H14M3 12H17M3 15.8H11"/>"#,
};
pub(super) static DISPLAY: Icon = Icon {
    name: "display",
    view: 20.,
    body: r#"<path d="M4 3.5H16Q18 3.5 18 5.5V12.5Q18 14.5 16 14.5H4Q2 14.5 2 12.5V5.5Q2 3.5 4 3.5ZM10 14.5V17.5M6.5 17.5H13.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/>"#,
};
pub(super) static SLIDERS: Icon = Icon {
    name: "adjustments",
    view: 20.,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M2.2 6H5.5M10 6H17.8M2.2 14H10M14.5 14H17.8"/><circle cx="7.7" cy="6" r="2.2"/><circle cx="12.3" cy="14" r="2.2"/></g>"#,
};
pub(super) static PLAY: Icon = Icon {
    name: "play",
    view: 20.,
    body: r#"<path d="M6 4.5Q6 2.9 7.5 3.8L16 9.1Q17.5 10 16 10.9L7.5 16.2Q6 17.1 6 15.5Z" fill="currentColor"/>"#,
};
pub(super) fn wordmark(t: Theme) -> El {
    icon(&MARK, 32.).color(t.text).role("img").label(BRAND)
}
pub(super) fn accent() -> Color {
    rune::oklch(0.57, 0.212, 257.)
}
pub(super) fn surface(t: Theme) -> El {
    col()
        .radius(15.)
        .fill(t.card.alpha(0.70))
        .border(0.6, t.text.alpha(0.105))
        .shadow(1., 3., Color::BLACK.alpha(0.055))
}
pub(super) fn rule(t: Theme) -> El {
    el().h(0.7).fill(t.text.alpha(0.105)).a11y_hidden()
}
pub(super) fn badge(glyph: &'static Icon, hue: f32) -> El {
    row()
        .size(26., 26.)
        .radius(7.)
        .center()
        .gradient(
            rune::oklch(0.723, 0.144, hue),
            rune::oklch(0.564, 0.178, hue),
        )
        .border_gradient(0.6, Color::WHITE.alpha(0.42), Color::BLACK.alpha(0.09))
        .shadow(1., 2., Color::BLACK.alpha(0.09))
        .child(icon(glyph, 17.).color(Color::WHITE))
        .a11y_hidden()
}
pub(super) fn cap(label: &str, t: Theme) -> El {
    row()
        .px(6.)
        .min_w(21.)
        .h(21.)
        .center()
        .radius(5.5)
        .fill(t.card.alpha(0.70))
        .border(0.6, t.text.alpha(0.15))
        .shadow(1., 1., Color::BLACK.alpha(0.1))
        .child(
            text(label)
                .font(sf(11.5, 470.).family(tok::Family::SystemMono))
                .color(t.text),
        )
}
pub(super) fn keys(labels: &[&str], t: Theme) -> El {
    labels
        .iter()
        .fold(row().gap(3.).center_y(), |e, label| e.child(cap(label, t)))
}

// One short spring per page. Rune keeps the outgoing render tree only for
// the dissolve, so the incoming controls are immediately interactive.
pub(super) fn swap(from: f32) -> rune::Transition {
    use rune::{Effect, Spring, SpringPair, Transition, Vec2};
    Transition {
        insertion: Effect {
            offset: Vec2::new(from, 0.),
            opacity: 0.,
            opacity_window: (0.23, 1.),
            ..Effect::IDENTITY
        },
        removal: Effect {
            opacity: 0.,
            opacity_window: (0.22, 1.),
            ..Effect::IDENTITY
        },
        ..Transition::opacity()
    }
    .springs(SpringPair::new(
        Spring::new(0.265, 0.02),
        Spring::new(0.16, 0.),
    ))
}

pub(super) fn glass(t: Theme, size: f32) -> El {
    row()
        .center()
        .h(size)
        .radius(size / 2.)
        .fill(t.text.alpha(0.09))
        .system_material(rune::SystemMaterial::Glass)
        .hover(t.text.alpha(0.07))
        .press(t.text.alpha(0.13))
        .press_scale(0.965)
        .focusable(true)
}

pub(super) fn plain_action(label: &str, t: Theme) -> El {
    row()
        .h(30.)
        .px(10.)
        .radius(15.)
        .center()
        .label(label)
        .hover(t.hover)
        .press_scale(0.965)
        .focusable(true)
        .child(text(label).font(sf(13., 500.)).color(t.text_secondary))
}

// A single ripple on an empty library. No idle render loop.
pub(super) fn signature(dark: bool) -> El {
    use rune::{Beat, Sequence};
    const HELLO: &[Beat] = &[
        Beat::new(0.),
        Beat::new(0.10).scale(0.84),
        Beat::new(0.29).scale(1.08),
        Beat::new(0.52),
    ];
    const WAVE: &[Beat] = &[Beat::new(0.), Beat::new(0.15).scale(1.24), Beat::new(0.42)];
    let eye = || {
        el().size(21., 21.).radius(10.5).fill(Color::WHITE).child(
            el().absolute(3.4, 3.4)
                .size(14.2, 14.2)
                .radius(7.1)
                .fill(Color::BLACK)
                .offset(5., 2.),
        )
    };
    let eyes = row()
        .size(78., 42.)
        .radius(21.)
        .fill(Color::BLACK)
        .border_gradient(0.75, Color::WHITE.alpha(0.25), Color::WHITE.alpha(0.08))
        .shadow(4., 10., Color::BLACK.alpha(0.18))
        .center()
        .gap(5.)
        .child(eye())
        .child(eye())
        .key("mascot")
        .sequence(Sequence::new(HELLO));
    let side = |reverse: bool| {
        let mut wave = row().gap(3.5).center_y().h(58.);
        let heights = [
            3., 7., 12., 6., 18., 26., 13., 35., 23., 42., 19., 12., 24., 9.,
        ];
        for i in 0..heights.len() {
            let j = if reverse { heights.len() - 1 - i } else { i };
            let tint = rune::oklch(
                if dark { 0.755 } else { 0.585 },
                0.158,
                227. + j as f32 * 2.8,
            );
            let pulse = Sequence::new(WAVE).delay((13 - j) as f64 * 0.018);
            wave = wave.child(
                el().size(3., heights[j])
                    .radius(1.5)
                    .fill(tint.alpha(0.18 + j as f32 * 0.062))
                    .sequence(pulse),
            );
        }
        wave
    };
    row()
        .center()
        .h(68.)
        .gap(11.)
        .a11y_hidden()
        .child(side(false))
        .child(eyes)
        .child(side(true))
}
