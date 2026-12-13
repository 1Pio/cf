// Like Segue, keep the background beneath the AppKit material host. Rune's
// transparent Metal drawable paints the content. Native controls sit above it.
use super::*;
use objc2::{AllocAnyThread, define_class};
use objc2_app_kit::{
    NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua,
    NSAutoresizingMaskOptions as Resize, NSColor, NSGradient, NSWindowOrderingMode,
};
use objc2_foundation::NSArray;

define_class!(
    // SAFETY: main-thread NSView. This leaf only paints the window background.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "ContextFrameBackdrop"]
    struct Backdrop;

    impl Backdrop {
        #[unsafe(method(isFlipped))]
        fn flipped(&self)->bool {true}

        #[unsafe(method(hitTest:))]
        fn hit(&self, _: NSPoint) -> *mut NSView { std::ptr::null_mut() }

        #[unsafe(method(isAccessibilityElement))]
        fn accessible(&self) -> bool { false }

        #[unsafe(method(drawRect:))]
        fn paint(&self, _: NSRect) {
            let dark = unsafe {
                let names = NSArray::from_slice(&[NSAppearanceNameDarkAqua, NSAppearanceNameAqua]);
                self.effectiveAppearance().bestMatchFromAppearancesWithNames(&names)
                    .is_some_and(|n| &*n == NSAppearanceNameDarkAqua)
            };
            let color = |r, g, b| NSColor::colorWithSRGBRed_green_blue_alpha(r, g, b, 1.);
            let (top,bottom) = if dark {
                (color(0.019, 0.020, 0.026), color(0.198,0.202,0.216))
            } else {
                (color(0.999,0.999,1.), color(0.905,0.918,0.942))
            };
            if let Some(gradient) = NSGradient::initWithStartingColor_endingColor(
                NSGradient::alloc(), &top, &bottom) {
                gradient.drawInRect_angle(self.bounds(), 90.);
            }
        }
    }
);

pub(super) fn install(handle: &rune::WindowHandle, app: &rune::AppHandle<State>) -> bool {
    handle
        .with_raw_handle(|raw| {
            let rune::raw_window_handle::RawWindowHandle::AppKit(win) = raw.as_raw() else {
                return false;
            };
            let Some(main) = MainThreadMarker::new() else {
                return false;
            };
            // SAFETY: with_raw_handle scopes the live AppKit content view. The
            // parent retains the new subview until the native window goes away.
            unsafe {
                let host = &*win.ns_view.as_ptr().cast::<NSView>();
                controls::install(host, app.clone());
                if host
                    .subviews()
                    .iter()
                    .any(|v| v.downcast_ref::<Backdrop>().is_some())
                {
                    return true;
                }
                host.setWantsLayer(true);
                let view = Backdrop::alloc(main).set_ivars(());
                let canvas: Retained<Backdrop> =
                    msg_send![super(view), initWithFrame: host.bounds()];
                canvas.setAutoresizingMask(Resize::ViewWidthSizable | Resize::ViewHeightSizable);
                canvas.setWantsLayer(true);
                host.addSubview_positioned_relativeTo(&canvas, NSWindowOrderingMode::Below, None);
                let Some(layer) = canvas.layer() else {
                    return false;
                };
                // AppKit glass stays at zero, with Rune above it at one.
                layer.setZPosition(-2.);
                canvas.setNeedsDisplay(true);
            }
            true
        })
        .unwrap_or(false)
}
pub(super) fn material(content: &NSView, radius: f64, prominent: bool) -> Option<Retained<NSView>> {
    let class = objc2::runtime::AnyClass::get(c"NSGlassEffectView")?;
    // SAFETY: the class lookup is also the availability check for macOS 26.
    // NSGlassEffectView is an NSView subclass and retains its content view.
    unsafe {
        let glass: Retained<NSView> = msg_send![class, new];
        let _: () = msg_send![&*glass, setContentView:content];
        let _: () = msg_send![&*glass, setCornerRadius:radius];
        if prominent {
            let tint = NSColor::colorWithSRGBRed_green_blue_alpha(0., 0.36, 0.92, 1.);
            let _: () = msg_send![&*glass, setTintColor:&*tint];
        }
        Some(glass)
    }
}
