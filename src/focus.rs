//! Content-aware prefilter for screen video. Static glyphs and small edits need
//! different treatment from a large photographic background moving on scroll.
use anyhow::{Context, Result, ensure};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString};
use objc2_core_graphics::*;
use objc2_core_video::*;
use std::ptr::{NonNull, null_mut};

#[derive(Clone, Copy, Default, PartialEq)]
pub struct Pointer {
    pub x: f32,
    pub y: f32,
    pub clicks: u32,
    pub held: bool,
}
impl Pointer {
    pub fn read(display: u32) -> Self {
        if crate::exercise::SYNTHETIC.load(std::sync::atomic::Ordering::Relaxed) {
            // Tests never follow the real pointer.
            return Self {
                x: 0.5,
                y: 0.5,
                ..Self::default()
            };
        }
        let state = CGEventSourceStateID::CombinedSessionState;
        let loc = CGEvent::location(CGEvent::new(None).as_deref());
        let b = CGDisplayBounds(display);
        Self {
            x: ((loc.x - b.origin.x) / b.size.width) as f32,
            y: ((loc.y - b.origin.y) / b.size.height) as f32,
            clicks: CGEventSource::counter_for_event_type(state, CGEventType::LeftMouseDown)
                .wrapping_add(CGEventSource::counter_for_event_type(
                    state,
                    CGEventType::RightMouseDown,
                )),
            held: CGEventSource::button_state(state, CGMouseButton::Left),
        }
    }
}

struct Lock<'a>(&'a CVPixelBuffer, CVPixelBufferLockFlags);
impl Drop for Lock<'_> {
    fn drop(&mut self) {
        unsafe {
            CVPixelBufferUnlockBaseAddress(self.0, self.1);
        }
    }
}
impl<'a> Lock<'a> {
    fn new(buf: &'a CVPixelBuffer, flags: CVPixelBufferLockFlags) -> Result<Self> {
        ensure!(
            CVPixelBufferGetPixelFormatType(buf) == kCVPixelFormatType_32BGRA,
            "Expected a BGRA surface"
        );
        ensure!(
            unsafe { CVPixelBufferLockBaseAddress(buf, flags) } == 0,
            "Cannot lock display surface"
        );
        let this = Self(buf, flags);
        ensure!(!CVPixelBufferGetBaseAddress(buf).is_null(), "No pixels");
        Ok(this)
    }
    fn pixels(&self) -> &[u32] {
        // BGRA surfaces have four-byte aligned rows, possibly with trailing padding.
        unsafe {
            std::slice::from_raw_parts(
                CVPixelBufferGetBaseAddress(self.0).cast(),
                CVPixelBufferGetBytesPerRow(self.0) / 4 * CVPixelBufferGetHeight(self.0),
            )
        }
    }
}

pub fn paint(
    w: usize,
    h: usize,
    write: impl FnOnce(&mut [u32], usize),
) -> Result<CFRetained<CVPixelBuffer>> {
    let mut raw = null_mut();
    ensure!(
        unsafe {
            CVPixelBufferCreate(
                None,
                w,
                h,
                kCVPixelFormatType_32BGRA,
                None,
                NonNull::from(&mut raw),
            )
        } == 0,
        "Cannot allocate frame"
    );
    fill(raw, write)
}

/// Recycled frames: no fresh pages to fault in for every picture. Not
/// IOSurface-backed on purpose. VideoToolbox then converts colour exactly as
/// before; its hardware path rounds differently and costs a little quality.
fn surfaces(w: usize, h: usize) -> Result<CFRetained<CVPixelBufferPool>> {
    let number = |n: usize| CFNumber::new_i64(n as i64);
    let attributes = unsafe {
        CFDictionary::<CFString, CFNumber>::from_slices(
            &[
                kCVPixelBufferPixelFormatTypeKey,
                kCVPixelBufferWidthKey,
                kCVPixelBufferHeightKey,
            ],
            &[
                &number(kCVPixelFormatType_32BGRA as usize),
                &number(w),
                &number(h),
            ],
        )
    };
    let mut raw = null_mut();
    ensure!(
        unsafe {
            CVPixelBufferPool::create(
                None,
                None,
                Some(attributes.as_opaque()),
                NonNull::from(&mut raw),
            )
        } == 0,
        "Cannot allocate frames"
    );
    Ok(unsafe { CFRetained::from_raw(NonNull::new(raw).context("Missing frames")?) })
}

fn fill(
    raw: *mut CVPixelBuffer,
    write: impl FnOnce(&mut [u32], usize),
) -> Result<CFRetained<CVPixelBuffer>> {
    let buf = unsafe { CFRetained::from_raw(NonNull::new(raw).context("Missing surface")?) };
    let h = CVPixelBufferGetHeight(&buf);
    let lock = Lock::new(&buf, CVPixelBufferLockFlags::empty())?;
    let stride = CVPixelBufferGetBytesPerRow(&buf) / 4;
    // Unique output, not handed to the encoder before unlock. A recycled
    // frame is only reissued after the encoder has released it.
    let pixels = unsafe {
        std::slice::from_raw_parts_mut(CVPixelBufferGetBaseAddress(&buf).cast(), stride * h)
    };
    write(pixels, stride);
    drop(lock);
    Ok(buf)
}

const TILE: usize = 32;
#[derive(Clone)]
struct Cell {
    last: [u8; 64],
    trail: f32,
    smooth: f32,
    change: f32,
    edges: f32,
}
pub struct Focus {
    w: usize,
    h: usize,
    cols: usize,
    cells: Vec<Cell>,
    frames: CFRetained<CVPixelBufferPool>,
    /// Luma samples of the frame being considered, per cell.
    seen: Vec<[u8; 64]>,
    last: u64,
    previous: Pointer,
    moving: bool,
    /// The capture loop offers the same frame until one is taken. Identical
    /// inputs get the identical answer without another look at the pixels.
    declined: Option<(u64, Pointer, u32)>,
}

fn luma(p: u32) -> u8 {
    (((p & 255) + ((p >> 8) & 255) * 2 + ((p >> 16) & 255)) >> 2) as u8
}
fn mean(a: u32, b: u32) -> u32 {
    (a & b) + (((a ^ b) & 0xfefefefe) >> 1)
}
fn blend(a: u32, b: u32, k: u32) -> u32 {
    let channel = |mask: u32| (((a & mask) * (256 - k) + (b & mask) * k) >> 8) & mask;
    // Do pairs of channels in separate lanes, shifting green to the low byte.
    channel(0x00ff00ff) | (((a >> 8 & 255) * (256 - k) + (b >> 8 & 255) * k) & 0xff00) | 0xff000000
}
impl Focus {
    pub fn new(w: usize, h: usize) -> Result<Self> {
        let cols = w.div_ceil(TILE);
        Ok(Self {
            frames: surfaces(w, h)?,
            w,
            h,
            cols,
            cells: vec![
                Cell {
                    last: [0; 64],
                    trail: 0.,
                    smooth: 0.,
                    change: 0.,
                    edges: 0.
                };
                cols * h.div_ceil(TILE)
            ],
            seen: vec![[0; 64]; cols * h.div_ceil(TILE)],
            last: 0,
            previous: Pointer::default(),
            moving: false,
            declined: None,
        })
    }
    pub fn process(
        &mut self,
        source: &CVPixelBuffer,
        ns: u64,
        p: Pointer,
        pressure: f32,
        force: bool,
        ink: &crate::ink::Ink,
    ) -> Result<Option<CFRetained<CVPixelBuffer>>> {
        let (w, h, cols) = (self.w, self.h, self.cols);
        ensure!(
            (
                CVPixelBufferGetWidth(source),
                CVPixelBufferGetHeight(source)
            ) == (w, h)
                && w % 2 == 0
                && h % 2 == 0,
            "Display geometry changed"
        );
        let offer = (ns, p, pressure.to_bits());
        if !force && self.declined == Some(offer) {
            return Ok(None);
        }
        let lock = Lock::new(source, CVPixelBufferLockFlags::ReadOnly)?;
        let src = lock.pixels();
        let stride = CVPixelBufferGetBytesPerRow(source) / 4;
        let click = p.held || p.clicks != self.previous.clicks;
        let cursor = (p.x - self.previous.x).abs() * w as f32
            + (p.y - self.previous.y).abs() * h as f32
            > 0.5;
        let dt = ns.saturating_sub(self.last) as f32 / 1e9;
        // Compare against the last *encoded* grid. Skipping a frame never erases
        // a change that should be visible at the next opportunity. Visit the
        // samples row by row, the order they are in memory.
        let mut counts = vec![(0u32, 0u32); self.cells.len()];
        for (i, y) in (0..h.div_ceil(TILE) * TILE).step_by(4).enumerate() {
            let line = &src[y.min(h - 1) * stride..];
            let (band, r) = (i / 8 * cols, i % 8 * 8);
            for (cell, x) in (band..band + cols).zip((0..w).step_by(TILE)) {
                let (last, seen) = (&self.cells[cell].last, &mut self.seen[cell]);
                let (diff, edge) = &mut counts[cell];
                for q in 0..8 {
                    let sx = (x + q * 4).min(w - 2);
                    let v = luma(line[sx]);
                    seen[r + q] = v;
                    *diff += u32::from(v.abs_diff(last[r + q]) > 10);
                    *edge += u32::from(v.abs_diff(luma(line[sx + 1])) > 34);
                }
            }
        }
        let mut active = 0;
        let mut edit = false;
        for (c, &(diff, edge)) in self.cells.iter_mut().zip(&counts) {
            c.change = diff as f32 / 64.;
            c.edges = (edge as f32 / 6.).min(1.);
            active += usize::from(diff >= 5);
            edit |= diff != 0;
        }
        let mass = active as f32 / self.cells.len() as f32;
        let moving = mass > 0.08;
        let settled = self.moving && !moving;
        let fps = if click || cursor {
            30.
        } else if moving {
            30. - pressure * 18.
        } else {
            20. - pressure * 9.
        };
        if !force && !click && !settled && (dt < 0.93 / fps || (!edit && !cursor && dt < 0.25)) {
            self.declined = Some(offer);
            return Ok(None);
        }
        self.declined = None;
        self.last = ns;
        self.previous = p;
        self.moving = moving;
        let decay = (-dt / 0.56).exp();
        for (i, (c, seen)) in self.cells.iter_mut().zip(&self.seen).enumerate() {
            let (x, y) = (i % cols * TILE, i / cols * TILE);
            let (dx, dy) = (
                (x + 16) as f32 - p.x * w as f32,
                (y + 16) as f32 - p.y * h as f32,
            );
            let distance = dx.hypot(dy);
            let radius = if click { 200. } else { 112. };
            let gaze = (1.7 - distance / radius).clamp(0., 1.);
            c.trail = (c.trail * decay).max(gaze * if click { 2. } else { 1. });
            // Protect local edits anywhere, and high-contrast text even on scroll.
            let protect = c
                .trail
                .min(1.)
                .max(c.edges)
                .max(if moving { 0. } else { 1. });
            let target = (0.35 + 0.65 * pressure) * (1. - protect) * (c.change * 4.).min(1.);
            c.smooth = if target < c.smooth {
                target
            } else {
                c.smooth * 0.45 + target * 0.55
            };
            c.last = *seen;
        }
        // Bilinear weights across the grid avoid a visible rectangular ROI.
        let rows = self.cells.len() / cols;
        let value =
            |x: usize, y: usize| self.cells[y.min(rows - 1) * cols + x.min(cols - 1)].smooth;
        let offset = |n: usize| {
            let i = n.saturating_sub(TILE / 2);
            (i / TILE, (i % TILE) as f32 / TILE as f32)
        };
        let mut raw = null_mut();
        ensure!(
            unsafe {
                CVPixelBufferPool::create_pixel_buffer(None, &self.frames, NonNull::from(&mut raw))
            } == 0,
            "Cannot allocate frame"
        );
        let output = fill(raw, |dst, step| {
            let mut column = vec![0.; cols + 1];
            for y in (0..h).step_by(2) {
                let (v, fy) = offset(y);
                for (u, c) in column.iter_mut().enumerate() {
                    *c = value(u, v) * (1. - fy) + value(u, v + 1) * fy;
                }
                let (top, bottom) = (&src[y * stride..][..w], &src[(y + 1) * stride..][..w]);
                let (out, below) = dst[y * step..].split_at_mut(step);
                let (out, below) = (&mut out[..w], &mut below[..w]);
                let mut x = 0;
                while x < w {
                    // Pixels up to the next cell centre share two column weights.
                    let (u, _) = offset(x);
                    let end = (TILE / 2 + TILE * (u + 1)).min(w);
                    if column[u] == 0. && column[u + 1] == 0. {
                        for i in x..end {
                            out[i] = top[i] | 0xff000000;
                            below[i] = bottom[i] | 0xff000000;
                        }
                    } else {
                        let blocks = (top[x..end].as_chunks().0.iter())
                            .zip(bottom[x..end].as_chunks().0)
                            .zip(out[x..end].as_chunks_mut().0)
                            .zip(below[x..end].as_chunks_mut().0);
                        for (j, (((&[a, b], &[c, d]), o), l)) in blocks.enumerate() {
                            if a == b && a == c && a == d {
                                // A flat block is its own mean.
                                (*o, *l) = ([a | 0xff000000; 2], [a | 0xff000000; 2]);
                                continue;
                            }
                            let fx = offset(x + 2 * j).1;
                            let k = ((column[u] * (1. - fx) + column[u + 1] * fx) * 256.) as u32;
                            let m = mean(mean(a, b), mean(c, d));
                            *o = [blend(a, m, k), blend(b, m, k)];
                            *l = [blend(c, m, k), blend(d, m, k)];
                        }
                    }
                    x = end;
                }
            }
            ink.draw(dst, step, w, h);
        })?;
        Ok(Some(output))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ink::Ink;
    #[test]
    fn protects_pointer_clicks_and_text_then_restores_the_whole_screen() {
        let (w, h) = (960, 320);
        let base = paint(w, h, |dst, _| dst.fill(0xff101010)).unwrap();
        let scroll = paint(w, h, |dst, stride| {
            for y in 0..h {
                for x in 0..w {
                    let v = if x > 800 && x % 2 == 1 {
                        0xff010101
                    } else if x % 2 == 1 {
                        0xff999999
                    } else {
                        0xff808080
                    };
                    dst[y * stride + x] = v;
                }
            }
        })
        .unwrap();
        let mut f = Focus::new(w, h).unwrap();
        let cursor = Pointer {
            x: 0.1,
            y: 0.5,
            ..Pointer::default()
        };
        let ink = Ink::default();
        f.process(&base, 0, cursor, 1., true, &ink).unwrap();
        let clicked = Pointer {
            clicks: 1,
            ..cursor
        };
        let surface = f
            .process(&scroll, 40_000_000, clicked, 1., false, &ink)
            .unwrap()
            .unwrap();
        let at = |surface: &CVPixelBuffer, x: usize| {
            let lock = Lock::new(surface, CVPixelBufferLockFlags::ReadOnly).unwrap();
            lock.pixels()[h / 2 * CVPixelBufferGetBytesPerRow(surface) / 4 + x]
        };
        assert_eq!(at(&surface, 96), 0xff808080);
        assert_eq!(
            at(&surface, 260),
            0xff808080,
            "click protects the surrounding region"
        );
        assert_ne!(at(&surface, 512), 0xff808080, "distant texture is smoothed");
        assert_eq!(
            at(&surface, 864),
            0xff808080,
            "strong edges outside focus survive"
        );
        let settled = f
            .process(&scroll, 80_000_000, clicked, 1., false, &ink)
            .unwrap()
            .unwrap();
        assert_eq!(at(&settled, 512), 0xff808080);
        assert!(
            f.process(&scroll, 90_000_000, clicked, 1., false, &ink)
                .unwrap()
                .is_none()
        );
    }
}
