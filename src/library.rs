use objc2::runtime::ProtocolObject;
use objc2_app_kit::NSPasteboard;
use objc2_foundation::{NSArray, NSFileManager, NSString, NSURL};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::Path,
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

fn expired(name: &str, now: u64, settings: &Settings) -> bool {
    let Some((stem, ext)) = name.split_once('.') else {
        return false;
    };
    if stem.len() != 13 || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let days = match ext {
        "mp4" | "partial.mp4" | "incomplete.mp4" | "cleaned.mp4" => settings.video_days,
        "speech" => settings.video_days.min(settings.text_days),
        "txt" => settings.text_days,
        _ => return false,
    };
    now.saturating_sub(stem.parse().unwrap()) >= days as u64 * 86_400_000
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
