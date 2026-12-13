//! Register only two Carbon shortcuts. No event tap, accessibility access,
//! global keyboard monitor or synthetic input is required.
use anyhow::{Result, ensure};
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags as Flags};
use objc2_core_graphics::{CGEvent, CGGetDisplaysWithPoint, CGMainDisplayID};
use std::{
    ffi::c_void,
    ptr::null_mut,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
};

type Handle = *mut c_void;
#[repr(C)]
#[derive(Default, Copy, Clone)]
struct Pair(u32, u32);
type Handler = unsafe extern "C" fn(Handle, Handle, Handle) -> i32;
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Handle;
    fn InstallEventHandler(
        target: Handle,
        handler: Handler,
        n: u32,
        types: *const Pair,
        data: Handle,
        out: *mut Handle,
    ) -> i32;
    fn RegisterEventHotKey(
        key: u32,
        modifiers: u32,
        id: Pair,
        target: Handle,
        options: u32,
        hotkey: *mut Handle,
    ) -> i32;
    fn UnregisterEventHotKey(key: Handle) -> i32;
    fn GetEventKind(event: Handle) -> u32;
    fn GetEventTime(event: Handle) -> f64;
    fn GetEventParameter(
        event: Handle,
        name: u32,
        ty: u32,
        out_ty: *mut u32,
        size: u32,
        out_size: *mut u32,
        out: *mut Pair,
    ) -> i32;
}
const KEY: u32 = u32::from_be_bytes(*b"keyb");
const SIGN: u32 = u32::from_be_bytes(*b"cFrm");
const CONTROL: u32 = 1 << 12;
const SHIFT: u32 = 1 << 9;
static ACTION: OnceLock<Sender<Action>> = OnceLock::new();
// The media thread can honour a queued stop even while the UI is busy.
pub static LAST_PRESS: AtomicU64 = AtomicU64::new(0);
static DOWN: AtomicBool = AtomicBool::new(false);
pub enum Action {
    Library,
    Toggle { ns: u64, display: u32 },
}
pub fn reopen() {
    if let Some(tx) = ACTION.get() {
        let _ = tx.send(Action::Library);
        crate::wake_main();
    }
}
pub fn cursor_screen() -> u32 {
    let point = CGEvent::location(CGEvent::new(None).as_deref());
    let mut id = 0;
    let mut count = 0;
    unsafe { CGGetDisplaysWithPoint(point, 1, &mut id, &mut count) };
    if count == 0 { CGMainDisplayID() } else { id }
}
// The two native delivery paths share the main thread. Only suppress a
// duplicate across paths. Two quick taps from one path must start and stop.
static LAST_LOCAL: AtomicBool = AtomicBool::new(false);
fn duplicate(previous: u64, was_local: bool, ns: u64, local: bool) -> bool {
    previous == ns || (was_local != local && previous.abs_diff(ns) < 25_000_000)
}
fn toggle(ns: u64, local: bool) {
    // A key delivered through both AppKit and Carbon represents one press.
    if duplicate(
        LAST_PRESS.load(Ordering::Acquire),
        LAST_LOCAL.load(Ordering::Relaxed),
        ns,
        local,
    ) {
        return;
    }
    if let Some(tx) = ACTION.get() {
        LAST_LOCAL.store(local, Ordering::Relaxed);
        LAST_PRESS.store(ns, Ordering::Release);
        let _ = tx.send(Action::Toggle {
            ns,
            display: cursor_screen(),
        });
        crate::wake_main();
    }
}

// Some app-targeted key equivalents go straight to the window and bypass
// WindowServer hotkeys. Only consume Ctrl+F inside our own app while armed.
fn local_key_equivalent() -> Option<Retained<AnyObject>> {
    let on_key = block2::RcBlock::new(|raw: std::ptr::NonNull<NSEvent>| {
        let key = unsafe { raw.as_ref() };
        let flags = key.modifierFlags();
        if key.keyCode() == 3
            && flags.contains(Flags::Control)
            && !flags.intersects(Flags::Option | Flags::Command | Flags::Shift | Flags::Function)
        {
            if !key.isARepeat() {
                toggle((key.timestamp() * 1e9).round() as u64, true);
            }
            null_mut()
        } else {
            raw.as_ptr()
        }
    });
    unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &on_key) }
}
unsafe extern "C" fn handler(_: Handle, event: Handle, _: Handle) -> i32 {
    let mut id = Pair::default();
    unsafe {
        let status = GetEventParameter(
            event,
            u32::from_be_bytes(*b"----"),
            u32::from_be_bytes(*b"hkid"),
            null_mut(),
            8,
            null_mut(),
            &mut id,
        );
        if status != 0 || id.0 != SIGN {
            return -9874;
        }
        let pressed = GetEventKind(event) == 5;
        if id.1 == 2 {
            if pressed {
                reopen()
            }
        } else if !DOWN.swap(pressed, Ordering::Relaxed) && pressed {
            toggle((GetEventTime(event) * 1e9).round() as u64, false);
        }
    }
    0
}

pub struct Keys {
    pub events: Receiver<Action>,
    toggle: Handle,
    library: Handle,
    local: Option<Retained<AnyObject>>,
}
impl Keys {
    pub fn new() -> Result<Self> {
        let (tx, events) = mpsc::channel();
        ensure!(ACTION.set(tx).is_ok(), "Already listening");
        let mut keys = Self {
            events,
            toggle: null_mut(),
            library: null_mut(),
            local: None,
        };
        unsafe {
            let target = GetApplicationEventTarget();
            let events = [Pair(KEY, 5), Pair(KEY, 6)];
            ensure!(
                InstallEventHandler(target, handler, 2, events.as_ptr(), null_mut(), null_mut())
                    == 0,
                "Keyboard shortcut registration failed"
            );
            ensure!(
                RegisterEventHotKey(
                    3,
                    CONTROL | SHIFT,
                    Pair(SIGN, 2),
                    target,
                    0,
                    &mut keys.library
                ) == 0,
                "Ctrl+Shift+F is already in use"
            );
        }
        Ok(keys)
    }
    pub fn enable(&mut self, enable: bool) -> Result<()> {
        unsafe {
            if self.toggle.is_null() && enable {
                ensure!(
                    RegisterEventHotKey(
                        3,
                        CONTROL,
                        Pair(SIGN, 1),
                        GetApplicationEventTarget(),
                        0,
                        &mut self.toggle
                    ) == 0,
                    "Ctrl+F is already in use"
                );
                self.local = local_key_equivalent();
            } else if !self.toggle.is_null() && !enable {
                if let Some(token) = self.local.take() {
                    NSEvent::removeMonitor(&token)
                }
                UnregisterEventHotKey(self.toggle);
                self.toggle = null_mut();
                DOWN.store(false, Ordering::Relaxed);
            }
        }
        Ok(())
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        let _ = self.enable(false);
        if !self.library.is_null() {
            unsafe {
                UnregisterEventHotKey(self.library);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn deduplicates_cross_delivery_but_keeps_quick_taps() {
        let first = 1_000_000_000;
        for local in [true, false] {
            assert!(super::duplicate(first, local, first, !local));
            assert!(super::duplicate(first, local, first + 50_000, !local));
            assert!(!super::duplicate(first, local, first + 10_000_000, local));
            assert!(!super::duplicate(first, local, first + 130_000_000, !local));
        }
    }
}
