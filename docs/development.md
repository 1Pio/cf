# Development

How cƒ works, how to build it and how to check it. Practical notes are in [docs](README.md) and measurements in [performance](performance/).

## How it works

cƒ is a Rust accessory app with a small [Rune](https://github.com/anomalyco/rune) interface.

- **Start.** [ScreenCaptureKit streams](../src/streams.rs) keep recent frames from each active display and microphone audio in memory. [Carbon shortcuts](../src/shortcuts.rs) give the [coordinator](../src/engine.rs) the time of the keypress. It selects the frame visible then on the display under the pointer. The audio resampler gradually corrects for microphone clock drift.
- **Keep detail where you point.** The [focus filter](../src/focus.rs) favors the pointer, recent clicks, sharp edges and small edits. During broad movement it softens distant textures and varies the frame rate. Detail returns as motion settles. cƒ draws the [ink](../src/ink.rs) after filtering.
- **Encode as you go.** The [encoder](../src/codec.rs) uses hardware HEVC and mono AAC at 24 kb/s. It caps the longer side at 1600 pixels and capture at 30 fps. It adjusts the video budget using the bytes already written. AVAssetWriter writes a movie fragment every two seconds.
- **Stop.** The coordinator checks that audio and video cover the stop time and excludes later screen changes. If it can't confirm the end, it marks the clip incomplete and skips the clipboard. A finished MP4 needs no further encoding.

The [capture service](../src/main.rs) handles interruptions, the [library](../src/library.rs) handles storage and retention, and [transcription](../src/transcribe.rs) runs in a separate background-priority process.

## Building and signing

There's no notarized download yet. `scripts/build-app.sh` builds an ad hoc signed app in `dist/`. macOS may ask for permissions again after a rebuild. Set `CF_SIGN_ID` to a local signing identity before running `scripts/build-app.sh` to keep the same signing identity across builds.

## Checks

These checks use synthetic inputs. They never record your screen or microphone. The recording checks need Apple silicon with a hardware HEVC encoder, Xcode, Rust and FFmpeg. `scripts/verify.sh doctor` prints the tool versions and verifies the app signature if built.

| Command | What it checks |
| --- | --- |
| `cargo test --locked --release` | Run the unit tests. |
| `scripts/verify.sh short` | Run tests and decode generated clips with FFmpeg, including a recording killed mid-write. |
| `scripts/verify.sh long` | Check that each of three 30-minute clips stays under 50,000,000 bytes and decodes correctly. Takes about eight minutes. |
| `scripts/verify.sh bench [name]` | Measure CPU, start and stop time and clip size while recording a generated screen. Writes `docs/performance/<name>.json` and redraws the chart. Takes about three minutes. |
| `scripts/verify.sh ui` | Capture window snapshots in light and dark mode. |
| `scripts/verify.sh speech` | Test the installed speech model with a synthesized voice. |

Rehearsal, window exclusion and live hardware checks are in the [verification guide](../.agents/skills/verify-cf/SKILL.md).

## CI

[CI](../.github/workflows/ci.yml) runs `cargo fmt --check`, Clippy with warnings denied, the unit tests and an ad hoc signed app build on macOS 15. Hosted runners have no hardware HEVC encoder, microphone or display, so the encoder and device checks stay in `scripts/verify.sh`. When GitHub has no Mac free, it fails a run after 15 minutes. [Retry](../.github/workflows/retry.yml) starts such a run again, up to three times.
