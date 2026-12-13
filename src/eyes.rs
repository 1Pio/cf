//! A tiny nonactivating overlay, in AppKit's bottom-left coordinate system.
//! The host owns the event loop and the capture state. Clicks only animate the lids.
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{
    NSBackingStoreType, NSBezierPath, NSColor, NSEvent, NSLineCapStyle, NSPanel, NSScreen,
    NSStatusWindowLevel, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior as Behavior,
    NSWindowSharingType, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSNumber, NSPoint, NSRect, NSSize, ns_string};
use std::{
    cell::Cell,
    f64::consts::{PI, TAU},
    time::Instant,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Hidden,
    Recording,
    Saving,
    Done,
    Error,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Face {
    notch: bool,
    gaze: NSPoint,
    blink: f64,
    squint: f64,
    merge: f64,
    spin: f64,
    finish: f64,
    error: bool,
}

#[derive(Default)]
struct ViewState {
    face: Cell<Face>,
    click: Cell<Option<Instant>>,
}

define_class!(
    // SAFETY: An NSView subclass confined to AppKit's main thread. Each selector
    // overrides the corresponding NSView/NSResponder method with its native ABI.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = ViewState]
    #[name = "ContextFrameEyes"]
    struct EyeView;
    impl EyeView {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_mouse(&self, _: Option<&NSEvent>) -> bool { true }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _: &NSEvent) {
            self.ivars().click.set(Some(Instant::now()));
        }

        #[unsafe(method(drawRect:))]
        fn draw(&self, _: NSRect) {
            self.ivars().face.get().paint(self.bounds());
        }
    }
);

pub struct Eyes {
    panel: Retained<NSPanel>,
    view: Retained<EyeView>,
    phase: Phase,
    display: u32,
    started: Instant,
    ticked: Instant,
    saving: Instant,
    center: NSPoint,
    gaze: NSPoint,
    visible: bool,
}

fn placement(screen: NSRect, top_left: NSRect, safe_top: f64, scale: f64) -> (NSRect, bool) {
    let top = screen.origin.y + screen.size.height;
    let notch = safe_top > 0. && top_left.size.width > 0.;
    let pixel = |n: f64| (n * scale).round() / scale;
    let frame = if notch {
        // Overlap the camera housing to cover the entire old bottom-left corner.
        let edge = top_left.origin.x + top_left.size.width;
        let x = pixel(edge - 1.70 * safe_top);
        NSRect::new(
            NSPoint::new(x, top - safe_top),
            NSSize::new(pixel(edge + 0.53 * safe_top) - x, safe_top),
        )
    } else {
        NSRect::new(
            NSPoint::new(
                pixel(screen.origin.x + screen.size.width / 2. - 25.),
                top - 22. - 2. / scale,
            ),
            NSSize::new(50., 22.),
        )
    };
    (frame, notch)
}

fn screen_for(mtm: MainThreadMarker, id: u32) -> Option<Retained<NSScreen>> {
    // NSScreen.CGDirectDisplayID only exists on macOS 26 and newer.
    NSScreen::screens(mtm)
        .iter()
        .find(|s| {
            s.deviceDescription()
                .objectForKey(ns_string!("NSScreenNumber"))
                .and_then(|v| v.downcast::<NSNumber>().ok())
                .is_some_and(|n| n.unsignedIntValue() == id)
        })
        .or_else(|| NSScreen::mainScreen(mtm))
}

impl Eyes {
    pub fn new() -> Self {
        let mtm = MainThreadMarker::new().expect("the overlay belongs on the main thread");
        let rect = NSRect::new(NSPoint::default(), NSSize::new(50., 22.));
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            NSPanel::alloc(mtm),
            rect,
            NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel,
            NSBackingStoreType::Buffered,
            false,
        );
        // SAFETY: We own the panel and the +initWithFrame: call follows NSView's ABI.
        let view: Retained<EyeView> = unsafe {
            panel.setReleasedWhenClosed(false);
            let this = EyeView::alloc(mtm).set_ivars(ViewState::default());
            msg_send![super(this), initWithFrame: rect]
        };
        panel.setOpaque(false);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setHasShadow(false);
        panel.setHidesOnDeactivate(false);
        panel.setBecomesKeyOnlyIfNeeded(true);
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setLevel(NSStatusWindowLevel + 1);
        panel.setCollectionBehavior(
            Behavior::CanJoinAllSpaces
                | Behavior::Stationary
                | Behavior::FullScreenAuxiliary
                | Behavior::IgnoresCycle,
        );
        // Supplemental to the capture stream's explicit application exclusion.
        panel.setSharingType(NSWindowSharingType::None);
        panel.setContentView(Some(&view));
        let now = Instant::now();
        Self {
            panel,
            view,
            phase: Phase::Hidden,
            display: 0,
            started: now,
            ticked: now,
            saving: now,
            center: NSPoint::default(),
            gaze: NSPoint::default(),
            visible: false,
        }
    }

    pub fn tick(&mut self, display: u32, phase: Phase) {
        let now = Instant::now();
        let changed = phase != self.phase;
        if changed {
            if self.phase != Phase::Saving {
                self.saving = now;
            }
            self.started = now;
            self.phase = phase;
            self.panel.setIgnoresMouseEvents(phase != Phase::Recording);
        }
        let age = now.duration_since(self.started).as_secs_f64();
        let lifetime = match phase {
            Phase::Hidden => 0.,
            Phase::Recording | Phase::Saving => f64::INFINITY,
            Phase::Done => 0.65,
            Phase::Error => 2.,
        };
        if age >= lifetime {
            if self.visible {
                self.panel.orderOut(None);
                self.visible = false;
            }
            return;
        }
        let state = self.view.ivars();
        let mut face = state.face.get();
        let place = !self.visible || self.display != display;
        if place {
            let Some(screen) = screen_for(self.panel.mtm(), display) else {
                return;
            };
            let (frame, notch) = placement(
                screen.frame(),
                screen.auxiliaryTopLeftArea(),
                screen.safeAreaInsets().top,
                screen.backingScaleFactor(),
            );
            let local = center(frame.size, notch);
            self.center = NSPoint::new(frame.origin.x + local.x, frame.origin.y + local.y);
            self.panel.setFrame_display(frame, false);
            face = Face {
                notch,
                ..Face::default()
            };
            self.display = display;
        }
        if phase == Phase::Recording {
            let mouse = NSEvent::mouseLocation();
            let dx = mouse.x - self.center.x;
            let dy = mouse.y - self.center.y;
            let gain = 7.25 / (dx * dx + dy * dy + 85. * 85.).sqrt();
            let dt = now.duration_since(self.ticked).as_secs_f64();
            let follow = if place || changed {
                1.
            } else {
                1. - (-dt / 0.042).exp()
            };
            self.gaze.x += (dx * gain - self.gaze.x) * follow;
            self.gaze.y += (dy * gain - self.gaze.y) * follow;
            // Quantize below a physical pixel to stop redrawing when the gaze settles.
            let snap = |v: f64| (v * 32.).round() / 32.;
            let click = state.click.get().map_or(1., |t| t.elapsed().as_secs_f64());
            face = Face {
                notch: face.notch,
                gaze: NSPoint::new(snap(self.gaze.x), snap(self.gaze.y)),
                blink: blink(age),
                squint: ease(click / 0.075) * (1. - ease((click - 0.17) / 0.19)),
                ..Face::default()
            };
        } else {
            let elapsed = now.duration_since(self.saving).as_secs_f64();
            let ready_at = (phase != Phase::Saving)
                .then(|| self.started.duration_since(self.saving).as_secs_f64());
            face.stop(elapsed, ready_at);
            face.error = phase == Phase::Error;
        }
        self.ticked = now;
        if place || state.face.get() != face {
            state.face.set(face);
            self.view.setNeedsDisplay(true);
        }
        if age > lifetime - 0.14 || place || changed {
            self.panel.setAlphaValue(ease((lifetime - age) / 0.14));
        }
        if !self.visible {
            self.panel.orderFrontRegardless();
            self.visible = true;
        }
    }
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn blink(age: f64) -> f64 {
    let t = age % 22.7;
    [3.1, 8.4, 8.69, 12.8, 19.7]
        .into_iter()
        .map(|start| {
            let d = t - start;
            ease(d / 0.057) * (1. - ease((d - 0.069) / 0.097))
        })
        .fold(0., f64::max)
}

fn center(size: NSSize, notch: bool) -> NSPoint {
    if notch {
        NSPoint::new(1.04 * size.height, 0.57 * size.height)
    } else {
        NSPoint::new(size.width * 0.5, size.height * 0.5)
    }
}

impl Face {
    fn stop(&mut self, elapsed: f64, ready_at: Option<f64>) {
        // Even a one-tick save gets a continuous morph. Never delay publication
        // of the file or clipboard for the animation.
        const MERGE: f64 = 0.115;
        let spin_time = ready_at.unwrap_or(f64::INFINITY).max(0.18).min(elapsed);
        self.merge = ease(elapsed / MERGE);
        self.spin = (spin_time - MERGE).max(0.) * TAU / 0.58;
        self.finish = ease((elapsed - spin_time) / 0.15);
    }

    fn paint(self, bounds: NSRect) {
        let h = bounds.size.height;
        NSColor::blackColor().setFill();
        let mut tile = bounds;
        let radius = if self.notch {
            // Clip three of the four corners outside the view.
            tile.size.height += h;
            tile.size.width += h;
            h * 0.39
        } else {
            h * 0.5
        };
        NSBezierPath::bezierPathWithRoundedRect_xRadius_yRadius(tile, radius, radius).fill();

        let c = center(bounds.size, self.notch);
        let point = |x: f64, y: f64| NSPoint::new(c.x + x * h / 32., c.y + y * h / 32.);
        let a = self.gaze.y.atan2(self.gaze.x);
        let d = self.gaze.x.hypot(self.gaze.y).max(0.001);
        // Close the pupils before the lids meet so a squint reads as two arcs.
        let closed = self.blink.max(self.squint);
        let (r, p) = (8.3, 5.55 * (1. - 0.999 * closed));
        // The pupil extends past the white. The two intersecting circles define
        // a crescent. Animate each crescent into half of the loading ring.
        let outer = ((r * r + d * d - p * p) / (2. * r * d))
            .clamp(-1., 1.)
            .acos();
        let inner = ((r * r - d * d - p * p) / (2. * p * d))
            .clamp(-1., 1.)
            .acos();
        let m = self.merge;
        let flat = (1. - m) * (0.92 * self.blink).max(0.84 * self.squint);
        NSColor::whiteColor().setFill();
        NSColor::whiteColor().setStroke();
        for side in [-1., 1.] {
            let path = NSBezierPath::bezierPath();
            let start = a + PI;
            let target = if side < 0. { PI } else { 0. };
            let turn = (target - start + PI).rem_euclid(TAU) - PI;
            let angle = start + turn * m - self.spin;
            if m < 1. {
                for (rad, cut, offset, winding) in [(r, outer, 0., 1.), (p, inner, d, -1.)] {
                    let radius = rad + (7.5 + 1.45 * winding - rad) * m;
                    let span = (PI - cut) * (1. - m) + 1.31 * m;
                    for i in 0..=48 {
                        let theta = angle + (i as f64 / 24. - 1.) * span * winding;
                        let x = theta.cos() * radius + (angle - PI).cos() * offset * (1. - m);
                        let y = theta.sin() * radius + (angle - PI).sin() * offset * (1. - m);
                        let arc = (1. - (x / r).powi(2)) * 3.5 * self.squint * (1. - m);
                        let pt = point(x + side * 10.95 * (1. - m), y * (1. - flat) + arc);
                        if i == 0 && winding > 0. {
                            path.moveToPoint(pt)
                        } else {
                            path.lineToPoint(pt)
                        }
                    }
                }
                path.closePath();
                path.fill();
            } else {
                // Choose the arm closest to this arc so the ring unfolds into
                // a single check. Errors use an unmistakable cross instead.
                let left = (side < 0.) == (self.spin.cos() >= 0.);
                let ((x0, y0), (x1, y1)) = match (self.error, left) {
                    (true, true) => ((-5.8, 5.8), (5.8, -5.8)),
                    (true, false) => ((-5.8, -5.8), (5.8, 5.8)),
                    (false, true) => ((-7.7, 0.1), (-2.2, -5.2)),
                    (false, false) => ((-2.2, -5.2), (8., 5.7)),
                };
                let t = self.finish;
                for i in 0..=24 {
                    let f = i as f64 / 24.;
                    let theta = angle + (2. * f - 1.) * 1.31;
                    let pt = point(
                        theta.cos() * 7.5 * (1. - t) + (x0 + f * (x1 - x0)) * t,
                        theta.sin() * 7.5 * (1. - t) + (y0 + f * (y1 - y0)) * t,
                    );
                    if i == 0 {
                        path.moveToPoint(pt)
                    } else {
                        path.lineToPoint(pt)
                    }
                }
                path.setLineCapStyle(NSLineCapStyle::Round);
                path.setLineWidth(2.9 * h / 32.);
                path.stroke();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fits_notch_and_centers_pill_on_offset_displays() {
        let screen = NSRect::new(NSPoint::new(-1600., -100.), NSSize::new(1600., 1000.));
        let left = NSRect::new(NSPoint::new(-1600., 868.), NSSize::new(700., 32.));
        let (tile, notch) = placement(screen, left, 32., 2.);
        assert!(notch);
        assert_eq!(tile.origin.y, 868.);
        assert!(tile.origin.x < -900. && tile.origin.x + tile.size.width > -900. + 12.);
        let (pill, notch) = placement(screen, NSRect::default(), 0., 2.);
        assert!(!notch);
        assert_eq!(pill.origin.x + pill.size.width / 2., -800.);
        assert_eq!(pill.origin.y + pill.size.height, 899.);
    }

    #[test]
    fn instant_completion_still_morphs_and_slow_completion_waits_for_confirmation() {
        let mut face = Face::default();
        face.stop(0.13, Some(0.002));
        assert_eq!(face.merge, 1.);
        assert!(face.spin > 0.);
        assert_eq!(face.finish, 0.);
        face.stop(0.34, Some(0.002));
        assert_eq!(face.finish, 1.);
        face.stop(30., None);
        assert_eq!(face.finish, 0.);
        face.stop(30.1, Some(30.));
        assert!(face.finish > 0. && face.finish < 1.);
        face.stop(30.2, Some(30.));
        assert_eq!(face.finish, 1.);
    }

    #[test]
    fn eyelids_reopen_between_blinks() {
        assert_eq!(blink(0.), 0.);
        assert_eq!(blink(3.16), 1.);
        assert_eq!(blink(3.3), 0.);
        assert_eq!(blink(22.7 + 3.16), 1.);
    }
}
