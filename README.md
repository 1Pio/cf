<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/mark-dark.svg">
    <img src="docs/media/mark-light.svg" alt="cƒ (Context Frame)" width="96" height="96">
  </picture>
</h1>

<p align="center">A screen and voice recorder for macOS, built for AI agents with native video and audio understanding, such as the latest models from OpenAI and Google.</p>

<p align="center">
  <a href="docs/media/demo.mp4"><img src="docs/media/demo.webp" alt="A developer circles a button in Safari and a red swatch in a code editor. The pasted clip flies to a Linux home server. Astra watches it and posts the fixed page in the same chat." width="880"></a><br>
  <a href="docs/media/demo.mp4">Watch with sound</a>
</p>

| Shortcut | |
|---|---|
| `⌃F` | Start or stop recording. |
| Hold `⌃` | Draw with the cursor. |
| `⌘V` | Paste the recording. |
| `⌃⇧F` | Open recent recordings, transcripts and settings. |

cƒ records the display under your cursor and your microphone. Drawings fade three seconds after releasing Control.

The finished MP4 reaches your clipboard in ~26 ms.<br>
A minute of recording is typically 1.5 MB.

## Install

Requires Apple silicon, macOS 15+, Xcode command line tools and [Rust](https://rustup.rs).

```sh
git clone https://github.com/1Pio/cf
cd cf
scripts/build-app.sh
open "dist/cƒ.app"
```

Grant screen recording and microphone access, then select **Activate**.

cƒ runs without a Dock or menu bar icon. Two eyes beside the notch indicate an active recording.

## Recording

cƒ keeps a rolling buffer in memory so recording starts on the first frame. Nothing is written to disk until you start recording. Disable *Keep capture ready* to release the microphone, displays and shortcut between sessions.

Video is encoded in hardware as you record. The encoder prioritises detail around your cursor, recent interactions and small changes on screen.

| | |
|---|---|
| Video | HEVC, up to 1600 px, 30 fps |
| Audio | AAC, mono, 24 kb/s |
| Size target | 50 MB per 30 minutes |
| Stop to clipboard | 26 ms |
| Recording CPU | 7% of one core |
| Idle memory | 65 MB |

[Measurements and methodology](docs/performance/)

## Transcription

Optional. Runs locally as a low-priority safety net.

```sh
scripts/setup-speech.sh
```

Installs Cohere Transcribe 2 and CrispASR (~2.4 GB). Transcripts appear alongside recordings in the library.

## Privacy

Recordings stay on your Mac in `~/Library/Application Support/Context Frame`.

By default, recordings move to the Trash after 5 days and transcripts after 35 days. Both are configurable.

cƒ excludes its own windows from recordings. Other windows and notifications remain visible. System audio is not recorded.

## Development

```sh
cargo test --locked --release
scripts/verify.sh short
scripts/verify.sh long
scripts/verify.sh bench
```

Recording tests use synthetic inputs and require FFmpeg.

[Performance](docs/performance/) · [Security](SECURITY.md) · [MIT](LICENSE)
