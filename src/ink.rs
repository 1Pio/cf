//! Control-held annotations. Sample only the modifier mask and the pointer.
//! The panel and the encoder draw the same immutable, display-local geometry.
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags as Flags, NSGraphicsContext,
    NSPanel, NSScreen, NSStatusWindowLevel, NSView, NSWindowAnimationBehavior,
    NSWindowCollectionBehavior as Behavior, NSWindowSharingType, NSWindowStyleMask,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext as Ctx, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGLineCap, CGLineJoin,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSRect, NSSize, ns_string};
use std::{cell::RefCell, sync::Arc};

const HOLD: u64 = 3_000_000_000;
const FADE: u64 = 420_000_000;
const WIDTH: f64 = 3.6;

#[derive(Clone, Default)]
pub struct Ink {
    size: NSSize,
    // Completed strokes are shared across snapshots. Only the growing stroke
    // and the list of references to earlier strokes need to change.
    strokes: Arc<Vec<Arc<Vec<NSPoint>>>>,
    alpha: f64,
}

impl Ink {
    pub fn visible(&self) -> bool {
        self.alpha > 0. && !self.strokes.is_empty()
    }

    /// The stride is in u32 pixels, including any row padding.
    pub fn draw(&self, pixels: &mut [u32], stride: usize, w: usize, h: usize) {
        if !self.visible() || w == 0 || h == 0 || stride < w || stride > pixels.len() / h {
            return;
        }
        let Some(rgb) = CGColorSpace::new_device_rgb() else {
            return;
        };
        // SAFETY: The checked mutable slice spans every row. This immediate-mode
        // bitmap context is released here and no image escapes the borrow.
        let Some(ctx) = (unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                w,
                h,
                8,
                stride * 4,
                Some(&rgb),
                CGImageByteOrderInfo::Order32Little.0 | CGImageAlphaInfo::PremultipliedFirst.0,
            )
        }) else {
            return;
        };
        Ctx::scale_ctm(
            Some(&ctx),
            w as f64 / self.size.width,
            h as f64 / self.size.height,
        );
        self.paint(&ctx, self.alpha);
    }

    fn paint(&self, ctx: &Ctx, alpha: f64) {
        let c = Some(ctx);
        Ctx::save_g_state(c);
        Ctx::set_rgb_stroke_color(c, 1., 0.13, 0.16, alpha);
        Ctx::set_line_width(c, WIDTH);
        Ctx::set_line_join(c, CGLineJoin::Round);
        Ctx::set_line_cap(c, CGLineCap::Round);
        Ctx::set_should_antialias(c, true);
        Ctx::begin_path(c);
        for points in self.strokes.iter() {
            let first = points[0];
            Ctx::move_to_point(c, first.x, first.y);
            // Arc through nearby samples but keep most of each long edge straight.
            // A sparse right angle can only be rounded within 6 points of its tip.
            for p in points.windows(3) {
                let entry = toward(p[1], p[0]);
                let exit = toward(p[1], p[2]);
                Ctx::add_line_to_point(c, entry.x, entry.y);
                Ctx::add_quad_curve_to_point(c, p[1].x, p[1].y, exit.x, exit.y);
            }
            let last = points[points.len() - 1];
            Ctx::add_line_to_point(c, last.x, last.y);
        }
        // One composite keeps intersections at the group's opacity during fades.
        Ctx::stroke_path(c);
        Ctx::restore_g_state(c);
    }
}

fn toward(from: NSPoint, to: NSPoint) -> NSPoint {
    let dx = to.x - from.x;
    let dy = to.y - from.y;
    let amount = (6. / dx.hypot(dy)).min(0.5);
    NSPoint::new(from.x + amount * dx, from.y + amount * dy)
}

// One sample of look-ahead smooths a shaky hand while the endpoint always
// touches the pointer. Sharp turns keep their original vertex. Even at high
// speed the filter can move a sample by at most two display points.
fn smooth(a: NSPoint, b: NSPoint, c: NSPoint) -> NSPoint {
    let (ax, ay) = (b.x - a.x, b.y - a.y);
    let (bx, by) = (c.x - b.x, c.y - b.y);
    let cosine = (ax * bx + ay * by) / (ax.hypot(ay) * bx.hypot(by)).max(f64::EPSILON);
    let weight = ((cosine - 0.16) * 2.).clamp(0., 1.) / 3.;
    let (x, y) = (bx - ax, by - ay);
    let amount = weight.min(2. / x.hypot(y));
    NSPoint::new(b.x + x * amount, b.y + y * amount)
}

#[derive(Default)]
struct Sketch {
    ink: Ink,
    armed: bool,
    pressed: bool,
    anchor: Option<NSPoint>,
    drawing: bool,
    released: Option<u64>,
}

impl Sketch {
    fn update(&mut self, flags: Flags, mouse: Option<NSPoint>, now: u64) -> Option<Ink> {
        let control = flags.contains(Flags::Control);
        if !control {
            self.armed = true;
        } else if flags.intersects(Flags::Shift | Flags::Command | Flags::Option | Flags::Function)
        {
            self.armed = false;
        }
        let pressed = self.armed && control;
        let mut changed = false;
        // Handle expiry before starting a new group, even after a stalled tick.
        if let Some(released) = self.released {
            let elapsed = now.saturating_sub(released).saturating_sub(HOLD);
            if elapsed >= FADE {
                self.ink = Ink {
                    size: self.ink.size,
                    ..Ink::default()
                };
                self.released = None;
                changed = true;
            } else if elapsed > 0 {
                let t = (FADE - elapsed) as f64 / FADE as f64;
                let alpha = if pressed { 1. } else { t * t * (3. - 2. * t) };
                changed = self.ink.alpha != alpha;
                self.ink.alpha = alpha;
            }
        }
        if pressed {
            self.released = None;
        } else if self.pressed && self.ink.visible() {
            self.released = Some(now);
        }
        self.pressed = pressed;
        if let Some(p) = mouse.filter(|_| pressed) {
            if let Some(last) = self.anchor {
                // Wait for motion. A stationary Control press (including Ctrl+F
                // to stop) should not stamp a dot on the last frame.
                if (p.x - last.x).hypot(p.y - last.y) >= 1. {
                    let strokes = Arc::make_mut(&mut self.ink.strokes);
                    // Limit the cost of taking a new immutable snapshot even
                    // when the user draws for a long time without lifting.
                    if !self.drawing || strokes.last().is_some_and(|s| s.len() >= 256) {
                        strokes.push(Arc::new(vec![last, p]));
                    } else {
                        let points = Arc::make_mut(strokes.last_mut().unwrap());
                        let i = points.len() - 1;
                        points[i] = smooth(points[i - 1], points[i], p);
                        points.push(p);
                    }
                    self.drawing = true;
                    self.anchor = Some(p);
                    self.ink.alpha = 1.;
                    changed = true;
                }
            } else {
                self.anchor = Some(p);
            }
        } else {
            // Re-entering from a different display starts a separate stroke.
            self.anchor = None;
            self.drawing = false;
        }
        changed.then(|| self.ink.clone())
    }
}

define_class!(
    // SAFETY: Standard main-thread NSView subclass with NSView's drawRect: ABI.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = RefCell<Ink>]
    #[name = "ContextFrameInk"]
    struct InkView;
    impl InkView {
        #[unsafe(method(drawRect:))]
        fn draw(&self, dirty: NSRect) {
            if let Some(graphics) = NSGraphicsContext::currentContext() {
                let ctx = graphics.CGContext();
                Ctx::clear_rect(Some(&ctx), dirty);
                // The window compositor fades the whole panel without a redraw.
                self.ivars().borrow().paint(&ctx, 1.);
            }
        }
    }
);

struct Overlay {
    panel: Retained<NSPanel>,
    view: Retained<InkView>,
}

impl Overlay {
    fn new(frame: NSRect) -> Self {
        let mtm = MainThreadMarker::new().expect("AppKit main thread");
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            frame,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: Rust owns the panel and initializes the subclass through NSView.
        let view: Retained<InkView> = unsafe {
            panel.setReleasedWhenClosed(false);
            let this = InkView::alloc(mtm).set_ivars(RefCell::default());
            let local = NSRect::new(NSPoint::default(), frame.size);
            msg_send![super(this), initWithFrame: local]
        };
        panel.setHasShadow(false);
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHidesOnDeactivate(false);
        panel.setIgnoresMouseEvents(true);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setSharingType(NSWindowSharingType::None);
        panel.setLevel(NSStatusWindowLevel);
        panel.setCollectionBehavior(
            Behavior::CanJoinAllSpaces
                | Behavior::Stationary
                | Behavior::FullScreenAuxiliary
                | Behavior::IgnoresCycle,
        );
        panel.setContentView(Some(&view));
        panel.setFrame_display(frame, false);
        Self { panel, view }
    }

    fn show(&self, ink: &Ink) {
        let old = self.view.ivars().replace(ink.clone());
        if !Arc::ptr_eq(&old.strokes, &ink.strokes) {
            // Smoothing updates the previous sample and its two adjacent corners.
            let points = ink.strokes.last().unwrap();
            let mut area = NSRect::new(points[points.len() - 1], NSSize::default());
            for p in points.iter().rev().take(4) {
                let max_x = (area.origin.x + area.size.width).max(p.x);
                let max_y = (area.origin.y + area.size.height).max(p.y);
                area.origin.x = area.origin.x.min(p.x);
                area.origin.y = area.origin.y.min(p.y);
                area.size = NSSize::new(max_x - area.origin.x, max_y - area.origin.y);
            }
            let margin = WIDTH + 2.;
            area.origin.x -= margin;
            area.origin.y -= margin;
            area.size.width += 2. * margin;
            area.size.height += 2. * margin;
            self.view.setNeedsDisplayInRect(area);
        }
        self.panel.setAlphaValue(ink.alpha);
        if !old.visible() {
            self.panel.orderFrontRegardless();
        }
    }
}

#[derive(Default)]
pub struct Pen {
    display: Option<u32>,
    frame: NSRect,
    sketch: Sketch,
    overlay: Option<Overlay>,
}

impl Pen {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn tick(&mut self, display: u32, recording: bool, now_ns: u64) -> Option<Ink> {
        let current = recording.then_some(display);
        if current != self.display {
            if let Some(layer) = self.overlay.take() {
                layer.panel.orderOut(None)
            }
            self.sketch = Sketch::default();
            self.display = None;
            if recording {
                let mtm = MainThreadMarker::new().expect("AppKit main thread");
                let screen = NSScreen::screens(mtm).iter().find(|s| {
                    s.deviceDescription()
                        .objectForKey(ns_string!("NSScreenNumber"))
                        .and_then(|v| v.downcast::<NSNumber>().ok())
                        .is_some_and(|n| n.unsignedIntValue() == display)
                })?;
                self.frame = screen.frame();
                self.sketch.ink.size = self.frame.size;
                self.display = current;
            }
        }
        if !recording {
            return None;
        }
        let flags = NSEvent::modifierFlags_class();
        let mouse = flags
            .contains(Flags::Control)
            .then(|| {
                let p = NSEvent::mouseLocation();
                NSPoint::new(p.x - self.frame.origin.x, p.y - self.frame.origin.y)
            })
            .filter(|p| {
                p.x >= 0.
                    && p.y >= 0.
                    && p.x < self.frame.size.width
                    && p.y < self.frame.size.height
            });
        let snapshot = self.sketch.update(flags, mouse, now_ns)?;
        if snapshot.visible() {
            self.overlay
                .get_or_insert_with(|| Overlay::new(self.frame))
                .show(&snapshot);
        } else if let Some(layer) = self.overlay.take() {
            layer.panel.orderOut(None);
        }
        Some(snapshot)
    }
}

/// Synthetic 1600 × 900 exercise, timed from the beginning of the gesture.
/// Replay a rough box and arrow in display points through the real pen model.
pub fn example(ns: u64) -> Ink {
    if ns >= 1_800_000_000 + HOLD + FADE {
        return Ink::default();
    }
    let mut s = Sketch::default();
    s.ink.size = NSSize::new(1600., 900.);
    s.update(Flags::empty(), None, 0);
    let strokes: &[&[(u64, f64, f64)]] = &[
        &[
            (80, 373., 312.),
            (380, 818., 316.),
            (475, 820., 410.),
            (785, 368., 409.),
            (880, 372., 310.),
        ],
        &[(1060, 1030., 563.), (1420, 840., 421.)],
        &[(1480, 902., 427.), (1630, 840., 421.), (1790, 850., 485.)],
    ];
    for points in strokes {
        if ns < points[0].0 * 1_000_000 {
            break;
        }
        let mut prev = points[0];
        for &(ms, x, y) in *points {
            let time = ms * 1_000_000;
            if ns < time {
                let f = (ns as f64 / 1e6 - prev.0 as f64) / (ms - prev.0) as f64;
                let p = NSPoint::new(prev.1 + (x - prev.1) * f, 900. - prev.2 - (y - prev.2) * f);
                s.update(Flags::Control, Some(p), ns);
                return s.ink;
            }
            s.update(Flags::Control, Some(NSPoint::new(x, 900. - y)), time);
            prev = (ms, x, y);
        }
        s.update(Flags::empty(), None, (prev.0 + 10) * 1_000_000);
    }
    s.update(Flags::empty(), None, ns);
    s.ink
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(s: &mut Sketch, x: f64, y: f64, now: u64) -> Option<Ink> {
        s.update(Flags::Control, Some(NSPoint::new(x, y)), now)
    }

    fn release(s: &mut Sketch, now: u64) -> Option<Ink> {
        s.update(Flags::empty(), None, now)
    }

    #[test]
    fn example_exercises_growth_hold_fade_and_clear() {
        assert!(!example(0).visible());
        assert_eq!(example(300_000_000).strokes.len(), 1);
        assert_eq!(example(1_400_000_000).strokes.len(), 2);
        assert_eq!(example(1_800_000_000).strokes.len(), 3);
        assert_eq!(example(4_800_000_000).alpha, 1.);
        assert_eq!(example(5_010_000_000).alpha, 0.5);
        assert!(!example(5_220_000_000).visible());
    }

    #[test]
    fn filter_damps_jitter_without_losing_corners_or_lagging_the_cursor() {
        let mut s = Sketch::default();
        release(&mut s, 0);
        sample(&mut s, 0., 10., 1);
        sample(&mut s, 4., 11., 2);
        let stroke = sample(&mut s, 8., 10., 3).unwrap();
        assert!(stroke.strokes[0][1].y < 10.5);
        assert_eq!(stroke.strokes[0].last().unwrap(), &NSPoint::new(8., 10.));
        let corner = NSPoint::new(90., 10.);
        assert_eq!(
            smooth(NSPoint::new(0., 10.), corner, NSPoint::new(90., 110.)),
            corner
        );
    }

    #[test]
    fn shortcut_must_be_released_and_stationary_presses_leave_no_dots() {
        let mut s = Sketch::default();
        assert!(sample(&mut s, 1., 10., 0).is_none());
        assert!(sample(&mut s, 30., 20., 1).is_none());
        release(&mut s, 2);
        assert!(sample(&mut s, 10., 20., 3).is_none());
        assert!(sample(&mut s, 10., 20., 4).is_none());
        assert!(
            s.update(
                Flags::Control | Flags::Shift,
                Some(NSPoint::new(90., 40.)),
                5
            )
            .is_none()
        );
        assert!(sample(&mut s, 90., 40., 6).is_none());
        assert!(!s.ink.visible());
        release(&mut s, 7);
        sample(&mut s, 90., 40., 8);
        assert!(sample(&mut s, 94., 40., 9).unwrap().visible());
    }

    #[test]
    fn new_press_revives_entire_group_and_last_release_starts_a_new_deadline() {
        let mut s = Sketch::default();
        release(&mut s, 0);
        sample(&mut s, 0., 1., 1);
        let first = sample(&mut s, 50., 20., 2).unwrap();
        release(&mut s, 3);
        assert!(release(&mut s, 3 + HOLD).is_none());
        let t = 3 + HOLD + FADE / 2;
        assert_eq!(release(&mut s, t).unwrap().alpha, 0.5);
        assert_eq!(sample(&mut s, 22., 10., t + 1).unwrap().alpha, 1.);
        let second = sample(&mut s, 60., 52., t + 2).unwrap();
        assert_eq!(second.strokes.len(), 2);
        assert_eq!(second.strokes[1][0], NSPoint::new(22., 10.));
        assert_eq!(first.strokes.len(), 1);
        assert_eq!(first.alpha, 1.);
        release(&mut s, t + 3);
        assert!(release(&mut s, t + 3 + HOLD).is_none());
        assert!(!release(&mut s, t + 3 + HOLD + FADE).unwrap().visible());
        assert!(release(&mut s, t + 4 + HOLD + FADE).is_none());
    }

    #[test]
    fn off_display_breaks_the_stroke_and_stalled_ticks_do_not_revive_expired_groups() {
        let mut s = Sketch::default();
        release(&mut s, 0);
        sample(&mut s, 10., 10., 1);
        sample(&mut s, 20., 20., 2);
        s.update(Flags::Control, None, 3);
        sample(&mut s, 50., 30., 4);
        assert_eq!(sample(&mut s, 100., 50., 5).unwrap().strokes.len(), 2);
        release(&mut s, 6);
        assert!(!sample(&mut s, 70., 3., HOLD + FADE + 6).unwrap().visible());
        assert_eq!(
            sample(&mut s, 72., 3., HOLD + FADE + 7)
                .unwrap()
                .strokes
                .len(),
            1
        );
    }

    #[test]
    fn bgra_stays_display_locked_with_rounded_corners_and_separate_strokes() {
        let mut s = Sketch::default();
        s.ink.size = NSSize::new(100., 60.);
        release(&mut s, 0);
        sample(&mut s, 10., 50., 1);
        sample(&mut s, 80., 50., 2);
        sample(&mut s, 80., 10., 3);
        release(&mut s, 4);
        sample(&mut s, 10., 10., 5);
        let ink = sample(&mut s, 10., 30., 6).unwrap();
        let stride = 208;
        let black = 0xff000000;
        let mut pixels = vec![black; stride * 120];
        ink.draw(&mut pixels, stride, 200, 120);
        let at = |x, y| pixels[y * stride + x];
        assert_eq!(at(90usize, 20usize) >> 16, 0xffff); // top edge at 2x scale
        assert_eq!(at(156, 24) >> 16, 0xffff); // near the rounded corner
        assert_eq!(at(160, 64) >> 16, 0xffff);
        assert_eq!(at(20, 85) >> 16, 0xffff);
        assert_eq!(at(90, 100), black); // no bridge after release
        assert_eq!(at(160, 19), black); // sharp tip rounded away
        assert!(
            pixels
                .chunks(stride)
                .all(|row| row[200..].iter().all(|p| *p == black))
        );
        let faded = Ink { alpha: 0.5, ..ink };
        let pixel = std::thread::spawn(move || {
            let mut pixels = vec![black; stride * 120];
            faded.draw(&mut pixels, stride, 200, 120);
            pixels[20 * stride + 90]
        })
        .join()
        .unwrap();
        assert!((126..=129).contains(&((pixel >> 16) & 255)));
        assert_eq!(pixel >> 24, 255);
    }
}
