# Contributing to cƒ

Thanks for helping. cƒ is small on purpose: one shortcut, one file, no account, no network. Changes that keep it that way are the easiest to accept.

## Set up

You need an Apple silicon Mac on macOS 15 or later, the Xcode Command Line Tools (`xcode-select --install`), [Rust](https://rustup.rs) stable and, for the checks below, FFmpeg (`brew install ffmpeg`).

```sh
git clone https://github.com/1Pio/cf.git && cd cf
scripts/build-app.sh          # builds and ad hoc signs dist/cƒ.app
scripts/verify.sh short       # tests, the app bundle and generated clips
```

macOS ties Microphone and Screen Recording permission to the app's signature. Ad hoc builds get a new signature each time, so macOS may ask again after a rebuild. Set `CF_SIGN_ID` to a local signing identity (`security find-identity -v -p codesigning`) to keep permissions across rebuilds.

## Checks

| Command | What it proves | Needs |
| --- | --- | --- |
| `cargo test --locked --release` | Unit tests: timing, audio resampling, the pen, retention, transcripts, recovery, UI layout | Nothing special. CI runs this |
| `scripts/verify.sh short` | Also: an interrupted stream saves its clip and capture re-arms; generated clips decode with exact track times; a recording killed mid-write still plays | Hardware HEVC encoder, FFmpeg |
| `scripts/verify.sh long` | Three generated 30-minute clips stay under 50,000,000 bytes with both tracks at exactly 1800 s | About a minute |
| `scripts/verify.sh speech` | A synthesized sentence comes back from the local speech model | `scripts/setup-speech.sh` first |
| `scripts/verify.sh ui` | Light and dark screenshots of every window state, from synthetic data | Nothing special |

None of these open your microphone or record your screen. Everything they generate goes into the ignored `artifacts/` folder. Live checks with real devices, and a rehearsal mode that drives the real app with a synthetic screen and tone, are described in the [verification guide](.agents/skills/verify-cf/SKILL.md).

CI runs `cargo fmt --check`, `cargo clippy -- -D warnings`, the unit tests and an app build on every pull request. Hosted runners have no hardware encoder, so run `scripts/verify.sh short` locally when you touch capture, encoding or the library.

## Where things live

| File | Responsibility |
| --- | --- |
| [`src/main.rs`](src/main.rs) | The recorder loop: arming, pausing while the screen is locked or asleep, recovery after interruptions, shortcut handling |
| [`src/streams.rs`](src/streams.rs) | ScreenCaptureKit streams per display, the microphone and its 16 kHz resampler |
| [`src/engine.rs`](src/engine.rs) | The media worker: starts on the frame visible at the key press, cuts audio on a sample grid, finishes the clip |
| [`src/focus.rs`](src/focus.rs), [`src/codec.rs`](src/codec.rs) | Content-aware prefilter, hardware HEVC, AAC and the bitrate budget |
| [`src/ink.rs`](src/ink.rs), [`src/eyes.rs`](src/eyes.rs) | The red pen and the eyes beside the notch |
| [`src/transcribe.rs`](src/transcribe.rs) | Crash-safe speech journal and the optional offline transcript |
| [`src/library.rs`](src/library.rs), [`src/ui/`](src/ui) | Settings, retention, the recording library window |

## Pull requests

- Keep each pull request to one change, with a test for behaviour that can be tested without devices.
- Describe how you verified it. Say which checks ran and on which Mac and macOS version.
- Never commit recordings, transcripts, logs with local paths or signing identities.
- Privacy is a feature. cƒ must not gain network access, analytics or uploads.
