//! Rune owns layout. AppKit tracks the controls at Rune's presentation
//! rectangles, including during a spring, a live resize or a scroll.
use super::*;
use objc2::{DefinedClass, define_class, sel};
use objc2_app_kit::{
    NSAccessibility, NSAutoresizingMaskOptions as Resize, NSButton, NSCellImagePosition, NSColor,
    NSControl, NSFont, NSImage, NSPopUpButton, NSSwitch,
};
use rune::live::Wake;
use std::{cell::RefCell, sync::Arc};

type Rect = rune::Live<[f32; 4]>;

define_class!(
    // SAFETY: main-thread view and action target for controls in this window.
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[name = "ContextFrameControls"]
    #[ivars = rune::AppHandle<State>]
    struct Overlay;

    impl Overlay {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool { true }

        #[unsafe(method(hitTest:))]
        fn hit(&self, p: NSPoint) -> *mut NSView {
            // SAFETY: return the original, unretained hit. Pass empty areas
            // through to Rune for scrolling, dragging and regular buttons.
            let hit: *mut NSView = unsafe { msg_send![super(self), hitTest:p] };
            if std::ptr::eq(hit, self as &NSView) { std::ptr::null_mut() } else { hit }
        }

        #[unsafe(method(performAction:))]
        fn clicked(&self, sender: &NSControl) {
            let Some(key) = HOST.with_borrow(|host| {
                host.as_ref()?.items.iter().find(|v| std::ptr::eq(&*v.control, sender)).map(|v|v.key)
            }) else {return};
            let on = sender.downcast_ref::<NSSwitch>().is_some_and(|s|s.state()!=0);
            let choice = sender.downcast_ref::<NSPopUpButton>().map_or(0, |m|m.selectedTag());
            self.ivars().update_if(move |s,tx| {
                match key {
                    // A queued second click on Next must not stand in for Activate.
                    "continue" | "activate" if matches!(s.page, Page::Setup)
                        && (key == "activate") == (s.welcome.step == setup::Step::Ready) => s.advance(),
                    "previous" | "skip-setup" | "cancel-setup" => s.navigate_setup(),
                    "privacy" => s.open_privacy(),
                    "settings-button" => s.page = Page::Settings,
                    "library-button" | "back-button" => s.page = Page::Library,
                    "copy-text" => s.copy_transcript(tx),
                    "arm" => s.change(|p|p.armed=on),
                    "clipboard" => s.change(|p|p.clipboard=on),
                    "speech" => s.change(|p|p.transcribe=on),
                    "video-days" => s.change(|p|p.video_days=choice as u32),
                    "text-days" => s.change(|p|p.text_days=choice as u32),
                    "language" => if let Some((code,_))=LANGUAGES.get(choice as usize) {
                        s.change(|p|p.language=code.to_string());
                    },
                    _ => return false,
                }
                true
            });
        }
    }
);

thread_local! {
    static HOST: RefCell<Option<Host>> = const {RefCell::new(None)};
}

struct Host {
    view: Retained<Overlay>,
    fixed: Retained<Overlay>,
    items: Vec<Item>,
    viewport: Rect,
    clipped: bool,
    wake: Arc<Wake>,
}

struct Item {
    key: &'static str,
    control: Retained<NSControl>,
    surface: Retained<NSView>,
    rect: Rect,
    used: bool,
}

fn fixed(key: &str) -> bool {
    matches!(
        key,
        "settings-button" | "back-button" | "library-button" | "copy-text"
    )
}

impl Host {
    fn position(&self) {
        // SAFETY: attachment and removal only happen on the main thread.
        let Some(parent) = (unsafe { self.view.superview() }) else {
            return;
        };
        let bounds = parent.bounds().size;
        let [left, top, width, height] = if self.clipped {
            self.viewport.get().map(f64::from)
        } else {
            [0., 0., bounds.width, bounds.height]
        };
        let y = if parent.isFlipped() {
            top
        } else {
            bounds.height - top - height
        };
        self.view.setFrame(NSRect::new(
            NSPoint::new(left, y),
            NSSize::new(width, height),
        ));
        // The Settings page springs in from the right. Keep its controls
        // transparent until Rune also starts revealing their labels. This
        // matters when an obscured window suspends midway through the spring.
        let reveal = 1. - (left.abs() / f64::from(PAGE_TRAVEL)).min(1.);
        self.view
            .setAlphaValue(((reveal - 0.23) / 0.77).clamp(0., 1.));
        self.fixed.setFrame(parent.bounds());
        for item in &self.items {
            let [x, y, w, h] = item.rect.get().map(f64::from);
            if fixed(item.key) {
                item.surface.setHidden(w <= 0. || h <= 0.);
                item.surface
                    .setFrame(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h)));
                continue;
            }
            let y = y - top;
            let hidden = w <= 0. || h <= 0. || y + h <= 0. || y >= height;
            item.surface.setHidden(hidden);
            if !hidden {
                item.surface
                    .setFrame(NSRect::new(NSPoint::new(x - left, y), NSSize::new(w, h)));
            }
        }
    }
}

pub(super) fn install(host: &NSView, app: rune::AppHandle<State>) {
    close();
    let overlay = |app| {
        let view = Overlay::alloc(host.mtm()).set_ivars(app);
        // SAFETY: NSView's designated initializer.
        let view: Retained<Overlay> =
            unsafe { msg_send![super(view),initWithFrame: host.bounds()] };
        view.setWantsLayer(true);
        view.setClipsToBounds(true);
        view.setHidden(true);
        host.addSubview(&view);
        if let Some(layer) = view.layer() {
            layer.setZPosition(2.);
        }
        view
    };
    let view = overlay(app.clone());
    let fixed = overlay(app);
    let viewport = rune::Live::new([0.; 4]);
    let wake = Wake::new(Arc::new(|| {
        HOST.with_borrow(|slot| {
            if let Some(host) = slot {
                host.wake.take_visible();
                host.position();
            }
        });
    }));
    viewport.source.subscribe(&wake);
    HOST.with_borrow_mut(|slot| {
        *slot = Some(Host {
            view,
            fixed,
            items: vec![],
            viewport,
            clipped: false,
            wake,
        })
    });
}

// The closed window and the ordinary recording list keep no native form controls.
pub(super) fn finish(root: El) -> El {
    HOST.with_borrow_mut(|slot| {
        if let Some(host) = slot {
            host.items.retain_mut(|i| {
                if std::mem::take(&mut i.used) {
                    true
                } else {
                    i.surface.removeFromSuperview();
                    false
                }
            });
            host.view
                .setHidden(!host.items.iter().any(|item| !fixed(item.key)));
            host.fixed
                .setHidden(!host.items.iter().any(|item| fixed(item.key)));
            if !host.items.is_empty() {
                host.position();
            }
        }
    });
    root
}

pub(super) fn viewport(scroll: El, clipped: bool) -> El {
    HOST.with_borrow_mut(|slot| {
        if let Some(host) = slot {
            host.clipped = clipped;
            if clipped {
                return scroll.drawn_rect_into(&host.viewport);
            }
        }
        scroll
    })
}

pub(super) fn close() {
    HOST.with_borrow_mut(|slot| {
        if let Some(host) = slot.take() {
            host.view.removeFromSuperview();
            host.fixed.removeFromSuperview();
        }
    });
}

fn mount(
    key: &'static str,
    label: &str,
    create: impl FnOnce(MainThreadMarker) -> (Retained<NSControl>, Retained<NSView>),
    update: impl FnOnce(&NSControl),
) -> Option<Rect> {
    HOST.with_borrow_mut(|slot| {
        let host = slot.as_mut()?;
        let i = host
            .items
            .iter()
            .position(|v| v.key == key)
            .unwrap_or_else(|| {
                let (control, surface) = create(host.view.mtm());
                // SAFETY: the parent is the weak target and implements performAction:
                // for all NSControl subclasses created here.
                unsafe {
                    control.setTarget(Some(&host.view));
                    control.setAction(Some(sel!(performAction:)));
                }
                surface.setHidden(true);
                if fixed(key) {
                    host.fixed.addSubview(&surface);
                } else {
                    host.view.addSubview(&surface);
                }
                let rect = Rect::new([0.; 4]);
                rect.source.subscribe(&host.wake);
                host.items.push(Item {
                    key,
                    control,
                    surface,
                    rect,
                    used: false,
                });
                host.items.len() - 1
            });
        let item = &mut host.items[i];
        item.used = true;
        item.control
            .setAccessibilityLabel(Some(&NSString::from_str(label)));
        update(&item.control);
        Some(item.rect.clone())
    })
}

pub(super) fn action(
    key: &'static str,
    label: &str,
    width: f32,
    height: f32,
    busy: bool,
) -> Option<El> {
    let primary = matches!(key, "activate" | "continue");
    let rect = mount(
        key,
        label,
        |mtm| {
            let button = NSButton::new(mtm);
            let font = if primary {
                NSFont::systemFontOfSize_weight(15.5, 0.27)
            } else {
                NSFont::systemFontOfSize_weight(13., 0.14)
            };
            button.setFont(Some(&font));
            if primary {
                button.setKeyEquivalent(&NSString::from_str("\r"));
            }
            let view =
                if let Some(glass) = backdrop::material(&button, f64::from(height / 2.), primary) {
                    button.setBordered(false);
                    if primary {
                        button.setContentTintColor(Some(&NSColor::whiteColor()));
                    }
                    glass
                } else {
                    button.clone().into_super().into_super()
                };
            (button.into_super(), view)
        },
        |control| {
            let button = control.downcast_ref::<NSButton>().unwrap();
            let title = NSString::from_str(label);
            if button.title() != title {
                button.setTitle(&title);
                let symbol = match key {
                    "settings-button" => Some("slider.horizontal.3"),
                    "library-button" => Some("chevron.left"),
                    "copy-text" if label == "Copied" => Some("checkmark"),
                    "copy-text" => Some("doc.on.doc"),
                    _ => None,
                };
                if let Some(symbol) = symbol
                    && let Some(image) = NSImage::imageWithSystemSymbolName_accessibilityDescription(
                        &NSString::from_str(symbol),
                        None,
                    )
                {
                    button.setImage(Some(&image));
                    button.setImagePosition(NSCellImagePosition::ImageLeading);
                    button.setImageHugsTitle(true);
                }
            }
            button.setEnabled(!busy);
        },
    )?;
    Some(el().key(key).size(width, height).drawn_rect_into(&rect))
}

pub(super) fn toggle(key: &'static str, label: &str, on: bool) -> Option<El> {
    let rect = mount(
        key,
        label,
        |mtm| {
            let switch = NSSwitch::new(mtm);
            switch.sizeToFit();
            (
                switch.clone().into_super(),
                switch.into_super().into_super(),
            )
        },
        |control| {
            let switch = control.downcast_ref::<NSSwitch>().unwrap();
            if (switch.state() != 0) != on {
                switch.setState(on as isize);
            }
        },
    )?;
    Some(el().key(key).size(54., 24.).drawn_rect_into(&rect))
}

pub(super) fn menu(
    key: &'static str,
    label: &str,
    selected: isize,
    choices: impl FnOnce() -> Vec<(isize, String)>,
) -> Option<El> {
    let width = if key == "language" { 138. } else { 110. };
    let rect = mount(
        key,
        label,
        |mtm| {
            let menu = NSPopUpButton::initWithFrame_pullsDown(
                NSPopUpButton::alloc(mtm),
                NSRect::default(),
                false,
            );
            let content = NSView::new(mtm);
            content.setFrameSize(NSSize::new(width, 28.));
            let view = if let Some(glass) = backdrop::material(&content, 14., false) {
                menu.setBordered(false);
                menu.setFrame(NSRect::new(
                    NSPoint::new(9., 0.),
                    NSSize::new(width - 15., 28.),
                ));
                menu.setAutoresizingMask(Resize::ViewWidthSizable | Resize::ViewHeightSizable);
                content.addSubview(&menu);
                glass
            } else {
                menu.clone().into_super().into_super().into_super()
            };
            (menu.into_super().into_super(), view)
        },
        |control| {
            let menu = control.downcast_ref::<NSPopUpButton>().unwrap();
            if menu.numberOfItems() == 0
                || (menu.selectedTag() != selected && !menu.selectItemWithTag(selected))
            {
                menu.removeAllItems();
                for (tag, title) in choices() {
                    menu.addItemWithTitle(&NSString::from_str(&title));
                    if let Some(item) = menu.lastItem() {
                        item.setTag(tag);
                    }
                }
                menu.selectItemWithTag(selected);
            }
        },
    )?;
    Some(el().key(key).size(width as f32, 28.).drawn_rect_into(&rect))
}
