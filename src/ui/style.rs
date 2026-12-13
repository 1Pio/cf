//! A small shared set of materials and marks for the Rune window.
use super::*;

pub(super) const BRAND: &str = "cƒ";

// Display the hooked ƒ explicitly. A few system UI fonts render U+0192
// almost identically to a plain f when the glyph is this small.
pub(super) static MARK: Icon = Icon {
    name: BRAND,
    view: 32.,
    body: r#"<path d="M13.4 12.1C12.6 10.5 11 9.8 9.1 9.8C5.1 9.8 2.6 12.8 2.6 16.7C2.6 20.9 5.4 23.4 9.2 23.4C11.3 23.4 12.9 22.4 13.8 20.9M29.6 4.1C26.1 2.8 23.8 4.4 23 8.4L19.5 24.1C18.7 27.5 17 29.2 13.6 28.1M18 11.5H27.5" fill="none" stroke="currentColor" stroke-width="3.55" stroke-linecap="round"/>"#,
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
    icon(&MARK, 25.).color(t.text).role("img").label(BRAND)
}
pub(super) fn accent() -> Color {
    rune::oklch(0.57, 0.212, 257.)
}
pub(super) fn surface(t: Theme) -> El {
    col()
        .radius(15.)
        .fill(t.card)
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
        .fill(t.card)
        .border(0.6, t.text.alpha(0.15))
        .shadow(1., 1., Color::BLACK.alpha(0.1))
        .child(text(label).font(TextStyle::new(11., 550.)).color(t.text))
}
pub(super) fn keys(labels: &[&str], t: Theme) -> El {
    labels
        .iter()
        .fold(row().gap(3.).center_y(), |e, label| e.child(cap(label, t)))
}

// The same eyes as the recording indicator, nestled between sound waves.
pub(super) fn signature(dark: bool) -> El {
    let eye = || {
        el().size(20., 20.).radius(10.).fill(Color::WHITE).child(
            el().absolute(9., 5.)
                .size(13., 13.)
                .radius(6.5)
                .fill(Color::BLACK),
        )
    };
    let eyes = row()
        .size(76., 41.)
        .radius(20.5)
        .fill(Color::BLACK)
        .border(0.6, Color::WHITE.alpha(0.1))
        .shadow(2., 5., Color::BLACK.alpha(0.13))
        .center()
        .gap(5.)
        .child(eye())
        .child(eye());
    let side = |reverse: bool| {
        let mut wave = row().gap(3.).center_y().h(48.).a11y_hidden();
        let heights = [4., 9., 6., 15., 24., 10., 34., 21., 46., 26., 12., 20., 6.];
        for i in 0..heights.len() {
            let j = if reverse { heights.len() - 1 - i } else { i };
            let tint = rune::oklch(if dark { 0.745 } else { 0.605 }, 0.16, 245. + j as f32 * 2.);
            wave = wave.child(
                el().size(3., heights[j])
                    .radius(1.5)
                    .fill(tint.alpha(0.24 + j as f32 / 17.)),
            );
        }
        wave
    };
    row()
        .center()
        .h(70.)
        .gap(10.)
        .a11y_hidden()
        .child(side(false))
        .child(eyes)
        .child(side(true))
}
