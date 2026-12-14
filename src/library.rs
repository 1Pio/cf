use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSArray, NSFileManager, NSString, NSURL};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub armed: bool,
    pub setup_pending: bool,
    pub clipboard: bool,
    pub transcribe: bool,
    pub video_days: u32,
    pub text_days: u32,
    pub language: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            armed: false,
            setup_pending: false,
            clipboard: true,
            transcribe: true,
            video_days: 5,
            text_days: 35,
            language: "auto".into(),
        }
    }
}
impl Settings {
    pub fn load(root: &Path) -> Self {
        let mut s: Self = fs::read(root.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        s.video_days = s.video_days.clamp(1, 90);
        s.text_days = s.text_days.clamp(1, 365);
        s
    }
    pub fn save(&self, root: &Path) -> io::Result<()> {
        atomic(root, "settings.json", &serde_json::to_vec_pretty(self)?)
    }
}
pub fn atomic(root: &Path, name: &str, data: &[u8]) -> io::Result<()> {
    let tmp = root.join(format!(".{name}-{}", std::process::id()));
    fs::write(&tmp, data)?;
    fs::rename(tmp, root.join(name))
}
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
pub fn copy_file(path: &Path) -> bool {
    write_file(path, &NSPasteboard::generalPasteboard())
}
pub fn write_file(path: &Path, board: &NSPasteboard) -> bool {
    if !path.is_file() {
        return false;
    }
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));

    let files = NSArray::from_slice(&[ProtocolObject::from_ref(&*url)]);
    board.clearContents();
    board.writeObjects(&files)
}

fn recording_name(name: &str) -> Option<(u64, &str)> {
    let (stem, ext) = name.split_once('.')?;
    if stem.len() != 13 || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some((stem.parse().ok()?, ext))
}

const COUNTER: &str = "recordings.json";

#[derive(Default, Serialize, Deserialize)]
pub struct Recordings {
    count: u64,
    latest: u64,
    #[serde(skip)]
    dirty: bool,
}

pub fn total(root: &Path) -> u64 {
    Recordings::load(root).ok().flatten().map_or(0, |r| r.count)
}

impl Recordings {
    fn load(root: &Path) -> io::Result<Option<Self>> {
        match fs::read(root.join(COUNTER)) {
            // Damaged metadata must not prevent recording or retention.
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).ok()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    // Run once under the recorder lock, before retention can remove evidence.
    // After migration only a final MP4 proves a publish interrupted before save.
    pub fn open(root: &Path) -> io::Result<Self> {
        let saved = Self::load(root)?;
        let seed = saved.is_none();
        let mut records = saved.unwrap_or_default();
        let mut videos = BTreeSet::new();
        let mut text = BTreeSet::new();
        let mut interrupted = BTreeSet::new();
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((id, ext)) = name.to_str().and_then(recording_name) else {
                continue;
            };
            if id <= records.latest || !entry.file_type()?.is_file() {
                continue;
            }
            match ext {
                "mp4" => videos.insert(id),
                "txt" if seed => text.insert(id),
                "partial.mp4" | "incomplete.mp4" if seed => interrupted.insert(id),
                _ => continue,
            };
        }
        // Checkpoints can produce text even for a clip that never completed.
        videos.extend(text.difference(&interrupted));
        if let Some(&latest) = videos.last() {
            records.latest = latest;
            records.count = records.count.saturating_add(videos.len() as u64);
        }
        records.dirty = seed || !videos.is_empty();
        records.flush(root)?;
        Ok(records)
    }

    pub fn published(&mut self, root: &Path, path: &Path) -> io::Result<()> {
        if let Some((id, "mp4")) = path
            .file_name()
            .and_then(|s| s.to_str())
            .and_then(recording_name)
            && id != self.latest
        {
            // The engine sends one notice per publication. A clock adjustment
            // can put a newly recorded clip before the recovery watermark.
            self.latest = self.latest.max(id);
            self.count = self.count.saturating_add(1);
            self.dirty = true;
        }
        self.flush(root)
    }

    pub fn flush(&mut self, root: &Path) -> io::Result<()> {
        if self.dirty {
            atomic(root, COUNTER, &serde_json::to_vec(self)?)?;
            self.dirty = false;
        }
        Ok(())
    }
}

/// A crash or power loss mid-clip leaves a `.partial.mp4`. Movie fragments
/// keep it playable up to its last two seconds, so list it as incomplete.
/// One that ended before its first fragment stays hidden until it expires.
/// Call only under the recorder lock, before any new clip can begin.
pub fn recover(root: &Path) -> io::Result<()> {
    let mut failed = Ok(());
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some((_, "partial.mp4")) = name.to_str().and_then(recording_name)
            && entry.file_type()?.is_file()
            && let Err(e) = promote(&entry.path())
        {
            failed = Err(e);
        }
    }
    failed
}

/// Lists one interrupted clip as incomplete if players can show it.
pub fn promote(partial: &Path) -> io::Result<Option<PathBuf>> {
    let target = partial.with_extension("").with_extension("incomplete.mp4");
    if target.exists() || !playable(partial)? {
        return Ok(None);
    }
    fs::rename(partial, &target)?;
    Ok(Some(target))
}

/// The movie header follows the first fragment's media. A file with a
/// complete header has at least one fragment that players can show.
fn playable(path: &Path) -> io::Result<bool> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    let mut at = 0;
    let mut head = [0; 16];
    while at + 16 <= len {
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head)?;
        let (size, header) = match u32::from_be_bytes(head[..4].try_into().unwrap()) {
            1 => (u64::from_be_bytes(head[8..].try_into().unwrap()), 16),
            size => (size.into(), 8),
        };
        if size < header || size > len - at {
            break;
        }
        if &head[4..8] == b"moov" {
            return Ok(true);
        }
        at += size;
    }
    Ok(false)
}

fn expired(name: &str, now: u64, settings: &Settings) -> bool {
    let Some((id, ext)) = recording_name(name) else {
        return false;
    };
    let days = match ext {
        "mp4" | "partial.mp4" | "incomplete.mp4" | "cleaned.mp4" => settings.video_days,
        "speech" => settings.video_days.min(settings.text_days),
        "txt" => settings.text_days,
        _ => return false,
    };
    now.saturating_sub(id) >= days as u64 * 86_400_000
}
pub fn prune(root: &Path, s: &Settings) -> io::Result<()> {
    let now = now_ms();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        if !expired(&entry.file_name().to_string_lossy(), now, s) || entry.file_type()?.is_symlink()
        {
            continue;
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(&entry.path().to_string_lossy()));
        NSFileManager::defaultManager()
            .trashItemAtURL_resultingItemURL_error(&url, None)
            .map_err(|e| io::Error::other(e.to_string()))?;
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lifetime_total_survives_retention_and_interrupted_publication() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("cf-count-{}-{}", std::process::id(), now_ms()));
        fs::create_dir(&root)?;
        for name in [
            "1700000000001.mp4",
            "1700000000001.txt",
            "1700000000002.txt",
            "1700000000003.cleaned.mp4",
            "1700000000004.partial.mp4",
            "1700000000004.txt",
            "1700000000005.incomplete.mp4",
            "1700000000005.txt",
            "status.txt",
            "1700000000006.txt.bak",
            "7.mp4",
        ] {
            fs::write(root.join(name), b"fixture")?;
        }
        fs::create_dir(root.join("1700000000007.mp4"))?;
        std::os::unix::fs::symlink("1700000000001.mp4", root.join("1700000000008.mp4"))?;
        let mut records = Recordings::open(&root)?;
        assert_eq!(total(&root), 2);
        let saved = root.join("1700000000010.mp4");
        fs::write(&saved, b"fixture")?;
        records.published(&root, &saved)?;
        records.published(&root, &saved)?;
        records.published(&root, &root.join("1700000000011.incomplete.mp4"))?;
        assert_eq!(total(&root), 3);

        // Simulate retention by moving the fixtures out of the library.
        let archive = root.join("archive");
        fs::create_dir(&archive)?;
        for entry in fs::read_dir(&root)? {
            let entry = entry?;
            if entry.file_name() != COUNTER && entry.path() != archive {
                fs::rename(entry.path(), archive.join(entry.file_name()))?;
            }
        }
        Recordings::open(&root)?;
        assert_eq!(total(&root), 3);
        fs::write(root.join("1700000000012.mp4"), b"fixture")?;
        fs::write(root.join("1700000000013.txt"), b"checkpoint")?;
        Recordings::open(&root)?;
        Recordings::open(&root)?;
        assert_eq!(total(&root), 4);
        Ok(())
    }

    #[test]
    fn interrupted_clips_are_listed_as_incomplete() -> io::Result<()> {
        let root =
            std::env::temp_dir().join(format!("cf-recover-{}-{}", std::process::id(), now_ms()));
        fs::create_dir(&root)?;
        let boxed = |kind: &[u8], body: &[u8]| {
            let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
            b.extend(kind);
            b.extend(body);
            b
        };
        // As AVAssetWriter leaves a fragmented movie: media, then its header.
        let fragment = [
            boxed(b"ftyp", b"isom"),
            boxed(b"mdat", &[7; 32]),
            boxed(b"moov", &[0; 24]),
            boxed(b"mdat", &[7; 8]),
        ]
        .concat();
        // Killed before the first fragment: no header.
        let early = [boxed(b"ftyp", b"isom"), boxed(b"mdat", &[7; 32])].concat();
        fs::write(root.join("1700000000001.partial.mp4"), &fragment)?;
        fs::write(root.join("1700000000002.partial.mp4"), b"new")?;
        fs::write(root.join("1700000000003.partial.mp4"), &early)?;
        fs::write(root.join("1700000000004.partial.mp4"), &fragment[..70])?;
        let mut huge = boxed(b"ftyp", b"isom");
        huge.extend(
            [0, 0, 0, 1, b'm', b'd', b'a', b't']
                .into_iter()
                .chain([255; 8]),
        );
        huge.extend(&fragment);
        fs::write(root.join("1700000000005.partial.mp4"), &huge)?;
        let mut short = boxed(b"ftyp", b"isom");
        short.extend([0, 0, 0, 1, b'm', b'o', b'o', b'v', 0, 0, 0, 0, 0, 0, 0, 12]);
        short.extend([0; 16]);
        fs::write(root.join("1700000000006.partial.mp4"), &short)?;
        fs::write(root.join("1700000000002.incomplete.mp4"), b"kept")?;
        fs::write(root.join("notes.partial.mp4"), b"unrelated")?;
        recover(&root)?;
        assert_eq!(
            fs::read(root.join("1700000000001.incomplete.mp4"))?,
            fragment
        );
        assert!(!root.join("1700000000001.partial.mp4").exists());
        assert_eq!(
            fs::read(root.join("1700000000002.incomplete.mp4"))?,
            b"kept"
        );
        assert!(root.join("notes.partial.mp4").exists());
        // Unplayable leftovers stay partial, hidden, and expire like videos.
        assert!(root.join("1700000000003.partial.mp4").exists());
        assert!(root.join("1700000000004.partial.mp4").exists());
        assert!(root.join("1700000000005.partial.mp4").exists());
        assert!(root.join("1700000000006.partial.mp4").exists());
        assert!(playable(&root.join("1700000000001.incomplete.mp4"))?);
        Ok(())
    }

    #[test]
    fn retention_is_separate_and_scoped() {
        let s = Settings::default();
        let t = 1700000000000;
        let day = 86_400_000;
        for suffix in [
            "mp4",
            "partial.mp4",
            "cleaned.mp4",
            "speech",
            "txt",
            "unknown",
        ] {
            let name = format!("{t}.{suffix}");
            assert!(!expired(&name, t + day * 5 - 1, &s));
            assert_eq!(
                expired(&name, t + day * 5, &s),
                matches!(suffix, "mp4" | "partial.mp4" | "cleaned.mp4" | "speech")
            );
            assert_eq!(expired(&name, t + day * 35, &s), suffix != "unknown");
        }
        assert!(!expired("test.mp4", t, &s));
        assert!(!expired("1700000000000.txt.bak", t + day * 40, &s));
    }
}
