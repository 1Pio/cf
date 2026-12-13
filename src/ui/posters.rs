//! Small, in-memory posters. Only the decoder thread opens recordings.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, Weak,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};

use objc2::{rc::autoreleasepool, runtime::AnyObject};
use objc2_av_foundation::{
    AVAssetImageGenerator, AVAssetReferenceRestrictions, AVURLAsset,
    AVURLAssetReferenceRestrictionsKey, AVURLAssetShouldSupportAliasDataReferencesKey,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo,
    CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_core_media::kCMTimeZero;
use objc2_foundation::{NSDictionary, NSNumber, NSString, NSURL};
use rune::Pixels;

use super::Library;

const WIDTH: usize = 180;
const HEIGHT: usize = 112;
const LIMIT: usize = 32; // At most 2.5 MiB of decoded RGBA.

pub(super) struct Poster {
    pub(super) pixels: Pixels,
    pub(super) seconds: Option<u64>,
}

type ResultCell = OnceLock<Option<Poster>>;
type Job = (PathBuf, Weak<ResultCell>);

struct Slot {
    id: i64,
    bytes: u64,
    incomplete: bool,
    path: PathBuf,
    visible: bool,
    queued: bool,
    reported: bool,
    result: Arc<ResultCell>,
}

#[derive(Default)]
pub(super) struct Posters {
    generation: u64,
    slots: VecDeque<Slot>,
    worker: Option<SyncSender<Job>>,
}

impl Posters {
    // A reopened window must report visibility again, even at the same scroll position.
    pub(super) fn key(&self, id: i64) -> String {
        format!("poster-{}-{id}", self.generation)
    }

    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.slots.clear();
    }

    pub(super) fn get(&self, id: i64) -> Option<&Poster> {
        let slot = self.slots.iter().find(|slot| slot.id == id)?;
        slot.result.get()?.as_ref()
    }

    pub(super) fn visible(&mut self, id: i64, on: bool, root: &Path, clips: &Library) {
        let existing = self.slots.iter().position(|slot| slot.id == id);
        if !on {
            if let Some(i) = existing {
                // Abandon pending jobs, but keep finished frames for reverse scrolling.
                if self.slots[i].result.get().is_some() {
                    self.slots[i].visible = false;
                } else {
                    self.slots.remove(i);
                }
            }
            return;
        }
        // Standalone mock libraries deliberately have no recordings directory.
        if root.as_os_str().is_empty() {
            return;
        }
        let Some(clip) = clips.get(&id) else { return };
        let Some(bytes) = clip.video_bytes else {
            return;
        };
        if let Some(i) = existing {
            let mut slot = self.slots.remove(i).unwrap();
            if slot.bytes == bytes && slot.incomplete == clip.incomplete {
                slot.visible = true;
                self.slots.push_back(slot);
                return;
            }
        }
        if self.slots.len() == LIMIT {
            let oldest = self
                .slots
                .iter()
                .position(|slot| !slot.visible)
                .unwrap_or(0);
            self.slots.remove(oldest);
        }
        let suffix = if clip.incomplete {
            "incomplete.mp4"
        } else {
            "mp4"
        };
        self.slots.push_back(Slot {
            id,
            bytes,
            incomplete: clip.incomplete,
            path: root.join(format!("{id}.{suffix}")),
            visible: true,
            queued: false,
            reported: false,
            result: Arc::default(),
        });
        if self.worker.is_none() {
            self.worker = worker();
        }
        self.submit();
    }

    // Never block the UI. A burst of scrolling may fill the queue with cancelled
    // requests. The next service tick retries any requests that couldn't fit.
    fn submit(&mut self) {
        let Some(worker) = &self.worker else { return };
        for slot in &mut self.slots {
            if !slot.queued {
                let job = (slot.path.clone(), Arc::downgrade(&slot.result));
                if worker.try_send(job).is_err() {
                    break;
                }
                slot.queued = true;
            }
        }
    }

    pub(super) fn refresh(&mut self, clips: &Library) -> bool {
        let mut changed = false;
        self.slots.retain_mut(|slot| {
            if !clips.get(&slot.id).is_some_and(|clip| {
                clip.video_bytes == Some(slot.bytes) && clip.incomplete == slot.incomplete
            }) {
                // Same id, new file: ask Rune to report the replacement's visibility.
                if clips
                    .get(&slot.id)
                    .is_some_and(|clip| clip.video_bytes.is_some())
                {
                    self.generation = self.generation.wrapping_add(1);
                }
                changed = true;
                return false;
            }
            if !slot.reported
                && let Some(result) = slot.result.get()
            {
                slot.reported = true;
                changed |= result.is_some();
            }
            true
        });
        self.submit();
        changed
    }
}

fn worker() -> Option<SyncSender<Job>> {
    let (tx, rx) = sync_channel::<Job>(LIMIT);
    thread::Builder::new()
        .name("poster".into())
        .spawn(move || {
            for (path, result) in rx {
                // No strong reference during decoding. Closing the window or expiring
                // a clip cancels queued work and makes in-flight results disposable.
                if result.strong_count() == 0 {
                    continue;
                }
                let poster = autoreleasepool(|_| decode(&path));
                if let Some(cell) = result.upgrade() {
                    let _ = cell.set(poster);
                }
            }
        })
        .ok()?;
    Some(tx)
}

// Synchronous AVFoundation calls run only on our serial worker.
#[allow(deprecated)]
fn decode(path: &Path) -> Option<Poster> {
    let url = NSURL::from_file_path(path)?;
    let references = NSNumber::new_usize(AVAssetReferenceRestrictions::ForbidAll.0);
    let aliases = NSNumber::new_bool(false);
    // SAFETY: These immutable AVFoundation keys take NSNumber values. Only
    // media contained in this local file may be used. The retained asset and
    // generator remain on this thread through the synchronous image request.
    let (image, duration) = unsafe {
        let options = NSDictionary::<NSString, AnyObject>::from_slices(
            &[
                AVURLAssetReferenceRestrictionsKey,
                AVURLAssetShouldSupportAliasDataReferencesKey,
            ],
            &[&*references, &*aliases],
        );
        let asset = AVURLAsset::URLAssetWithURL_options(&url, Some(&options));
        let generator = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        generator.setAppliesPreferredTrackTransform(true);
        generator.setMaximumSize(CGSize::new(WIDTH as f64, HEIGHT as f64));
        // The recorder always writes a keyframe at time zero.
        generator.setRequestedTimeToleranceAfter(kCMTimeZero);
        generator.setRequestedTimeToleranceBefore(kCMTimeZero);
        let image = generator
            .copyCGImageAtTime_actualTime_error(kCMTimeZero, std::ptr::null_mut())
            .ok()?;
        (image, asset.duration().seconds())
    };
    Some(Poster {
        pixels: pixels(&image)?,
        seconds: (duration.is_finite() && duration > 0.).then(|| duration.round().max(1.) as u64),
    })
}

fn pixels(image: &CGImage) -> Option<Pixels> {
    let w = CGImage::width(Some(image));
    let h = CGImage::height(Some(image));
    if !(1..=WIDTH).contains(&w) || !(1..=HEIGHT).contains(&h) {
        return None;
    }
    let mut rgba = vec![0u8; w * h * 4];
    let info = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: The sRGB name is a Core Graphics constant. The context draws
    // into w*h RGBA pixels and is released before Rust accesses the buffer.
    let context = unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        CGBitmapContextCreate(rgba.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), info)?
    };
    let rect = CGRect::new(CGPoint::new(0., 0.), CGSize::new(w as f64, h as f64));
    CGContext::draw_image(Some(&context), rect, Some(image));
    drop(context);
    // Composite any transparency over black for Rune's straight-alpha pixels.
    for alpha in rgba.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    Some(Pixels::from_rgba(w as u32, h as u32, rgba))
}

#[cfg(test)]
mod tests {
    use super::super::Clip;
    use super::*;

    fn clip() -> Clip {
        Clip {
            video_bytes: Some(512),
            ..Default::default()
        }
    }

    #[test]
    fn one_repaint_per_success_and_expiry_cancels_pending_results() {
        let (tx, rx) = sync_channel(1);
        let mut cache = Posters {
            worker: Some(tx),
            ..Default::default()
        };
        let mut clips = Library::from([(1, clip()), (2, clip())]);
        let root = Path::new("fixtures");
        cache.visible(1, true, root, &clips);
        cache.visible(1, true, root, &clips);
        cache.visible(2, true, root, &clips);
        let (path, target) = rx.try_recv().unwrap();
        assert_eq!(path, root.join("1.mp4"));
        let poster = Poster {
            pixels: Pixels::from_rgba(1, 1, vec![255; 4]),
            seconds: Some(2),
        };
        assert!(target.upgrade().unwrap().set(Some(poster)).is_ok());
        assert!(cache.refresh(&clips));
        assert!(!cache.refresh(&clips));
        assert_eq!(cache.get(1).unwrap().seconds, Some(2));
        let (path, pending) = rx.try_recv().unwrap();
        assert_eq!(path, root.join("2.mp4"));
        clips.get_mut(&1).unwrap().video_bytes = None;
        clips.remove(&2);
        assert!(cache.refresh(&clips));
        assert!(cache.get(1).is_none());
        assert!(pending.upgrade().is_none());
    }

    #[test]
    fn rapid_scrolling_and_close_drop_stale_work() {
        let (tx, rx) = sync_channel(LIMIT);
        let mut cache = Posters {
            worker: Some(tx),
            ..Default::default()
        };
        let clips = (0..=LIMIT as i64)
            .map(|id| (id, clip()))
            .collect::<Library>();
        for &id in clips.keys() {
            cache.visible(id, true, Path::new("fixtures"), &clips);
        }
        assert_eq!(cache.slots.len(), LIMIT);
        assert!(rx.try_recv().unwrap().1.upgrade().is_none());
        let key = cache.key(1);
        cache.clear();
        assert_ne!(key, cache.key(1));
        assert!(rx.try_iter().all(|(_, target)| target.upgrade().is_none()));
    }
}
