//! Crash recovery and offline transcription run separately from video delivery.
use std::{
    collections::BTreeSet,
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{Mutex, OnceLock, mpsc},
    thread::{self, JoinHandle},
    time::Duration,
};

pub const LANGUAGES: &[&str] = &[
    "auto", "en", "de", "ar", "el", "es", "fr", "it", "ja", "ko", "nl", "pl", "pt", "vi", "zh",
];
const ENGINE: &str = "models/crispasr-0.8.59/crispasr";
const MODEL: &str = "models/cohere-transcribe-2-q8_0.gguf";

/// The installer checks both releases against pinned SHA-256 digests. Keep
/// this inexpensive enough for the settings panel to call during refreshes.
pub fn ready(root: &Path) -> bool {
    [
        (ENGINE, 29_921_288),
        ("models/crispasr-0.8.59/libc2pa_c.dylib", 18_762_880),
        (MODEL, 2_313_732_064),
    ]
    .iter()
    .all(|(path, bytes)| {
        root.join(path)
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() == *bytes)
    })
}

const RATE: usize = 16_000;
const BLOCK: usize = RATE / 4;
const MAX_SECONDS: usize = 25;
static WRITERS: Mutex<Vec<JoinHandle<()>>> = Mutex::new(Vec::new());
static WAKE: OnceLock<mpsc::Sender<PathBuf>> = OnceLock::new();

/// No filesystem operations, waits for inference, or model allocations in push / drop.
/// The queue covers 16 seconds of disk stalls. Overload is explicitly reported.
pub struct Journal {
    send: mpsc::SyncSender<Vec<i16>>,
    pending: Vec<i16>,
}

impl Journal {
    pub fn new(root: &Path, id: u64, language: &str) -> io::Result<Self> {
        let dir = root.join(format!("{id}.speech"));
        let lang = checked_language(language)?;
        DirBuilder::new().mode(0o700).create(&dir)?;
        let (send, recv) = mpsc::sync_channel(64);
        let writer = thread::Builder::new()
            .name("speech-journal".into())
            .spawn(move || {
                if let Err(e) = checkpoint(&dir, lang, recv) {
                    eprintln!(
                        "Could not checkpoint audio for the safety transcript ({})",
                        e.kind()
                    );
                }
            })?;
        let mut writers = WRITERS.lock().unwrap();
        writers.retain(|w| !w.is_finished());
        writers.push(writer);
        Ok(Self {
            send,
            pending: Vec::with_capacity(BLOCK),
        })
    }

    pub fn push(&mut self, mut pcm: &[i16]) -> io::Result<()> {
        while !pcm.is_empty() {
            let take = (BLOCK - self.pending.len()).min(pcm.len());
            self.pending.extend_from_slice(&pcm[..take]);
            pcm = &pcm[take..];
            if self.pending.len() == BLOCK {
                self.flush()?;
            }
        }
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            let packet = std::mem::replace(&mut self.pending, Vec::with_capacity(BLOCK));
            self.send
                .try_send(packet)
                .map_err(|e| io::Error::other(e.to_string()))?;
        }
        Ok(())
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        if self.flush().is_err() {
            eprintln!("Could not checkpoint the end of the safety transcript");
        }
    }
}

/// Call after dropping all journals, only at process exit. Does not wait for ASR.
pub fn drain() {
    for writer in std::mem::take(&mut *WRITERS.lock().unwrap()) {
        let _ = writer.join();
    }
}

fn checked_language(input: &str) -> io::Result<&'static str> {
    LANGUAGES
        .iter()
        .copied()
        .find(|&lang| lang == input)
        .ok_or_else(|| io::Error::other("Unsupported transcription language"))
}

fn checkpoint(dir: &Path, lang: &str, recv: mpsc::Receiver<Vec<i16>>) -> io::Result<()> {
    let mut offset = 0;
    let mut blocks = recv.into_iter().peekable();
    while blocks.peek().is_some() {
        let path = dir.join(format!("{offset:012}.{lang}.work"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        // A crash releases the lock. An unfinished last window is then eligible
        // on restart, including its exact sample count up to the last write.
        file.lock()?;
        file.write_all(b"PCM\n")?;
        let mut samples = 0;
        let mut bytes = Vec::with_capacity(BLOCK * 2);
        for block in blocks.by_ref() {
            bytes.clear();
            bytes.extend(block.iter().flat_map(|s| s.to_le_bytes()));
            file.write_all(&bytes)?;
            samples += block.len();
            // Checkpoint the first words early. Later windows favour a pause
            // near the end. Even continuous speech stays below the 35 s limit.
            let limit = if offset == 0 { 8 } else { MAX_SECONDS };
            if samples >= limit * RATE
                || (samples >= (limit - 3) * RATE && block.iter().all(|s| s.unsigned_abs() < 240))
            {
                break;
            }
        }
        file.sync_data()?;
        drop(file);
        offset += samples;
        if let Some(wake) = WAKE.get() {
            let _ = wake.send(dir.to_owned());
        }
    }
    Ok(())
}

pub fn start(root: PathBuf) {
    let (wake, recv) = mpsc::channel();
    if WAKE.set(wake).is_ok() {
        thread::spawn(move || worker(&root, &root, recv));
    }
}

// One startup scan covers interrupted jobs. Sleep indefinitely when caught up,
// or retry failed jobs and missing installations once a minute.
fn worker(root: &Path, models: &Path, recv: mpsc::Receiver<PathBuf>) {
    let mut pending: BTreeSet<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "speech"))
        .collect();
    loop {
        if !pending.is_empty() && ready(models) {
            pending.retain(|dir| {
                if dir.parent() != Some(root) || !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                    return false;
                }
                let Some(id) = dir
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .and_then(|s| s.parse::<u64>().ok())
                else {
                    return false;
                };
                let dest = root.join(format!("{id}.txt"));
                if let Err(err) = transcribe(dir, &dest, |lang, audio| infer(models, lang, audio)) {
                    eprintln!(
                        "Speech checkpoint could not be processed ({}). Will retry.",
                        err.kind()
                    );
                    return true;
                }
                false
            });
        }
        let next = if pending.is_empty() {
            recv.recv().ok()
        } else {
            match recv.recv_timeout(Duration::from_secs(60)) {
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                result => result.ok(),
            }
        };
        let Some(dir) = next else { return };
        pending.insert(dir);
        pending.extend(recv.try_iter());
    }
}

fn replace(stage: &Path, dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut out = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .mode(0o600)
        .open(stage)?;
    out.write_all(bytes)?;
    out.sync_data()?;
    fs::rename(stage, dest)
}

/// Each working record transitions atomically from audio to text. This keeps
/// only pending audio and a replayable text index, even after an interrupted
/// publish. A record's position comes from its first sample, never wall time.
fn transcribe(
    dir: &Path,
    dest: &Path,
    mut decode: impl FnMut(&str, &[u8]) -> io::Result<String>,
) -> io::Result<()> {
    let mut chunks: Vec<_> = fs::read_dir(dir)?
        .flatten()
        .filter_map(|entry| {
            if !entry.file_type().ok()?.is_file() {
                return None;
            }
            let name = entry.file_name();
            let (offset, language) = name.to_str()?.strip_suffix(".work")?.split_once('.')?;
            Some((
                offset.parse::<u64>().ok()?,
                checked_language(language).ok()?,
                entry.path(),
            ))
        })
        .collect();
    chunks.sort_unstable();
    let mut text = String::new();
    let mut changed = false;
    let mut failure = None;
    for (_, lang, path) in chunks {
        let mut file = File::open(&path)?;
        if file.try_lock().is_err() {
            continue;
        }
        if file.metadata()?.len() > (MAX_SECONDS * RATE * 2 + 4) as u64 {
            continue;
        }
        let mut data = Vec::new();
        file.read_to_end(&mut data)?;
        let words = if let Some(pcm) = data.strip_prefix(b"PCM\n") {
            if pcm.len() < 2 {
                continue;
            }
            let samples = &pcm[..pcm.len() & !1];
            let result = if samples.iter().all(|&b| b == 0) {
                Ok(String::new())
            } else {
                decode(lang, samples)
            };
            match result {
                Ok(words) => {
                    replace(
                        &dir.join(".update"),
                        &path,
                        format!("TXT\n{words}").as_bytes(),
                    )?;
                    changed = true;
                    words
                }
                Err(err) => {
                    failure = Some(err);
                    continue;
                }
            }
        } else if let Some(bytes) = data.strip_prefix(b"TXT\n") {
            String::from_utf8_lossy(bytes).into_owned()
        } else {
            continue;
        };
        if !words.trim().is_empty() {
            text.push_str(words.trim());
            text.push('\n');
        }
    }
    if !text.is_empty() && (changed || fs::read(dest).ok().as_deref() != Some(text.as_bytes())) {
        replace(&dir.join(".transcript"), dest, text.as_bytes())?;
    }
    failure.map_or(Ok(()), Err)
}

fn infer(root: &Path, lang: &str, pcm: &[u8]) -> io::Result<String> {
    // A separate, background-priority process releases the full model after
    // inference. Audio stays off the command line. No cache or service needed.
    let mut child = Command::new("/usr/sbin/taskpolicy")
        .arg("-b")
        .arg(root.join(ENGINE))
        .args([
            "--backend",
            "cohere_v2",
            "-t",
            "2",
            "-l",
            lang,
            "-np",
            "-nt",
            "-m",
        ])
        .arg(root.join(MODEL))
        .args(["-f", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let count = pcm.len() as u32;
    let mut input = child.stdin.take().unwrap();
    let send = (|| {
        input.write_all(b"RIFF")?;
        input.write_all(&(36 + count).to_le_bytes())?;
        input.write_all(b"WAVEfmt \x10\0\0\0\x01\0\x01\0")?;
        input.write_all(&(RATE as u32).to_le_bytes())?;
        input.write_all(&(RATE as u32 * 2).to_le_bytes())?;
        input.write_all(b"\x02\0\x10\0data")?;
        input.write_all(&count.to_le_bytes())?;
        input.write_all(pcm)
    })();
    drop(input);
    let result = child.wait_with_output()?;
    send?;
    if !result.status.success() {
        return Err(io::Error::other("Offline transcription failed"));
    }
    String::from_utf8(result.stdout).map_err(io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        // Tests run in parallel and the clock ticks in microseconds.
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "context-frame-asr-{}-{nonce}-{n}",
            std::process::id()
        ));
        DirBuilder::new().mode(0o700).create(&path).unwrap();
        path
    }

    #[test]
    fn checkpoints_have_no_gaps_and_compact_after_transcription() {
        let root = fixture();
        let dir = root.join("1.speech");
        let mut journal = Journal::new(&root, 1, "de").unwrap();
        let input: Vec<_> = (0..(9 * RATE + 31))
            .map(|i| (i as i16).wrapping_mul(19))
            .collect();
        for block in input.chunks(1531) {
            journal.push(block).unwrap();
        }
        drop(journal);
        drain();
        let mut replay = Vec::new();
        let mut calls = 0;
        let text = root.join("1.txt");
        transcribe(&dir, &text, |lang, pcm| {
            assert_eq!(lang, "de");
            calls += 1;
            replay.extend(
                pcm.as_chunks::<2>()
                    .0
                    .iter()
                    .copied()
                    .map(i16::from_le_bytes),
            );
            Ok(format!("  Teil {calls}  "))
        })
        .unwrap();
        assert_eq!(replay, input);
        assert_eq!(fs::read_to_string(text).unwrap(), "Teil 1\nTeil 2\n");
        for slot in fs::read_dir(dir).unwrap().flatten() {
            assert!(slot.metadata().unwrap().len() < 30);
        }
    }

    #[test]
    fn finished_windows_are_readable_while_recording_continues() {
        let root = fixture();
        let dir = root.join("3.speech");
        let dest = root.join("3.txt");
        let mut journal = Journal::new(&root, 3, "auto").unwrap();
        journal.push(&vec![900; 9 * RATE]).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(3);
        while !dest.exists() && std::time::Instant::now() < deadline {
            transcribe(&dir, &dest, |_, data| {
                assert_eq!(data.len(), 8 * RATE * 2);
                Ok("partial".into())
            })
            .unwrap();
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(fs::read_to_string(&dest).unwrap(), "partial\n");
        journal.push(&[901; 12]).unwrap();
        drop(journal);
        drain();
        transcribe(&dir, &dest, |_, data| {
            assert_eq!(data.len(), (RATE + 12) * 2);
            Ok("tail".into())
        })
        .unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "partial\ntail\n");
    }

    #[test]
    fn interrupted_and_failed_windows_recover_in_place_and_in_order() {
        let dir = fixture();
        let dest = dir.join("transcript.txt");
        let first = dir.join("000000000000.auto.work");
        let last = dir.join("000000000020.auto.work");
        let mut active = File::create_new(&last).unwrap();
        active.lock().unwrap();
        active.write_all(b"PCM\n42!").unwrap();
        fs::write(&first, b"PCM\n12").unwrap();
        assert!(
            transcribe(&dir, &dest, |_, bytes| {
                assert_eq!(bytes, b"12");
                Err(io::Error::other("model not loaded"))
            })
            .is_err()
        );
        assert_eq!(fs::read(&first).unwrap(), b"PCM\n12");
        assert!(!dest.exists());
        drop(active);
        assert!(
            transcribe(&dir, &dest, |_, bytes| match bytes {
                b"42" => Ok("second".into()),
                _ => Err(io::Error::other("retry")),
            })
            .is_err()
        );
        assert_eq!(fs::read_to_string(&dest).unwrap(), "second\n");
        transcribe(&dir, &dest, |_, bytes| {
            assert_eq!(bytes, b"12");
            Ok("first".into())
        })
        .unwrap();
        transcribe(&dir, &dest, |_, _| unreachable!()).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "first\nsecond\n");
        assert!(Journal::new(&dir, 1, "../bad").is_err());
    }

    #[test]
    #[ignore = "requires local Q8 installation and a 16kHz mono signed little-endian synthetic speech fixture"]
    fn installed_q8() {
        let root = PathBuf::from(std::env::var_os("HOME").unwrap())
            .join("Library/Application Support/Context Frame");
        assert!(ready(&root));
        let bytes = fs::read(std::env::var_os("CF_TEST_PCM").expect("set CF_TEST_PCM")).unwrap();
        let pcm: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(i16::from_le_bytes)
            .collect();
        let records = fixture();
        let mut journal = Journal::new(&records, 2, "auto").unwrap();
        for block in pcm.chunks(BLOCK) {
            journal.push(block).unwrap();
            thread::sleep(Duration::from_millis(1));
        }
        drop(journal);
        drain();
        let dest = records.join("2.txt");
        let (wake, recv) = mpsc::channel();
        drop(wake);
        worker(&records, &root, recv);
        let text = fs::read_to_string(dest).unwrap();
        println!("Synthetic transcript: {text}");
        assert!(text.to_lowercase().contains("blue button"));
    }
}
