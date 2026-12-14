<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/mark-dark.svg">
    <img src="docs/media/mark-light.svg" alt="cƒ (Context Frame)" width="96" height="96">
  </picture>
</h1>

<p align="center"><strong>Circle the thing. Say what you want. Paste the clip into GPT-6.3-Astra.</strong><br>
A one-shortcut screen and voice recorder for macOS.</p>

<p align="center">
  <a href="docs/media/demo.mp4"><img src="docs/media/demo.webp" alt="A developer deletes a long prompt, circles a misplaced Start trial button in red and draws an arrow under the price. They paste the 502 KB clip into Astra on a remote dev box. The button moves into place." width="880"></a>
</p>

- Press `Control` + `F` to record your screen and voice.
- Hold `Control` to draw with your cursor.
- Press `Control` + `F` again. The finished MP4 immediately lands on your clipboard. 
- Press `⌘` + `V` in your agent chat or a message to a teammate.

A 14-second clip of talking and drawing came to **502 KB**. Even with your agent on a remote dev box, a minute of video is only about **1.5 MB**.

## Quick start

cƒ (Context Frame) is an open-source macOS app.
You'll need Apple silicon, macOS 15 or later, the Xcode command line tools and [stable Rust](https://rustup.rs). There's no notarized download yet. Build it from source and open it with these commands.

```sh
git clone https://github.com/1Pio/cf
cd cf
scripts/build-app.sh
open "dist/cƒ.app"
```

Choose **Allow access**, approve the screen recording and microphone prompts, then choose **Activate**. Wait for **Ready**.

Move the pointer to the display you want to record and press **Control+F**. Two eyes beside the notch tell you you're recording. There's no Dock icon or menu bar item.

## Keys

| Shortcut | Action |
| --- | --- |
| **Control+F** | Start recording the display under the pointer and your microphone. Press again to stop and copy the clip. |
| **Hold Control and move** | Draw in red. The ink fades three seconds after you release Control. |
| **⌘V** | Paste the MP4 into an app that accepts files. |
| **Control+Shift+F** | Open the library for recent clips, transcripts and settings. |

## Why Astra

> "See this button? Move it up, right under the price, and match the padding of the other cards."

cƒ is built for **GPT-6.3-Astra**, which watches the whole clip with its sound. Your words, your pointer and your ink arrive together, so "this button" comes with the button circled and "match the padding" with the example underlined.

Gemini 4 Neon can watch the clips too, though it takes longer to respond. If you're sending one to a person, any Mac or iPhone can play it. Other players need HEVC support.

## Privacy

**No account. No uploads.** cƒ saves clips on your Mac in `~/Library/Application Support/Context Frame`. By default, media moves to the Trash after 5 days and transcripts after 35 days. You can change both in settings.

**Why are the macOS indicators on?** While cƒ is ready, it keeps the displays and microphone open. The rolling buffer stays in memory. Nothing is saved until you press **Control+F**. Capture pauses and releases the microphone when the screen locks, the displays sleep or another user is active.

Turn off **Keep capture ready** to release the displays and microphone and give **Control+F** back to other apps. In text fields it normally moves the cursor forward.

**Check the display before sharing.** cƒ hides its own windows. Notifications and other apps on the recorded display can still appear. The microphone can pick up nearby speakers. cƒ doesn't record system audio.

<details>
<summary>Bluetooth headset audio</summary>

If your headset is the default input, macOS switches it to call quality while the microphone is open, even when cƒ is just waiting. Choose the built-in microphone as the default input to keep music at full quality.

</details>

<details>
<summary>Optional local transcripts</summary>

Run `scripts/setup-speech.sh` to install the pinned [Cohere Transcribe 2 Q8_0 model](https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF) and [CrispASR runtime](https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59) (about 2.4 GB). cƒ then transcribes clips locally in the background. Read them in the library next to each clip.

Unfinished work resumes on launch. Until a chunk becomes text, its audio can remain in the clip's `.speech` directory up to the earlier retention deadline.

</details>

Report security issues privately following [SECURITY.md](SECURITY.md).

## Clip sizes and performance

| Recording | MP4 size |
| --- | ---: |
| 14 seconds of talking and drawing | 502 KB |
| 1 minute | About 1.5 MB |
| 5 minutes of mixed activity | 6.4 MB |

cƒ targets **under 50 MB for 30 minutes**. Dense motion can cost detail or frames, and the file can still exceed the target. cƒ keeps oversized clips and shows a warning.

In a test that scrolls the screen continuously and draws on it every few seconds, recording uses about **7% of one CPU core**, half of what it used before. The clip reaches the clipboard about **26 ms** after the stop command. The test feeds a generated screen and tone through the real recording pipeline on an M5 Pro. See [how it is measured, the chart and the before and after results](docs/performance/).

<details>
<summary>Long recordings, stop time and idle use</summary>

`scripts/verify.sh long` generates a grid and a tone. The mixed recordings alternate still frames, pointer gestures and scrolling. The continuous scroll keeps the grid and texture moving.

| 30-minute synthetic recording | MP4 size | Time to finish writing |
| --- | ---: | ---: |
| Mixed, HEVC | 39.08 MB | 24.1 ms |
| Mixed, H.264 | 44.77 MB | 6.4 ms |
| Continuous scroll, HEVC | 45.42 MB | 9.6 ms |

The last column measures only the writer's final step. In a separate live check on an earlier build, **49.6 ms** elapsed from pressing **Control+F** to the finished file. Clipboard copying and transcription were off.

Ready and idle on a Mac with two displays, cƒ used about **1.5% of one CPU core** and **65 MB of memory**.

</details>

<details>
<summary>How it works</summary>

cƒ is a Rust accessory app with a small [Rune](https://github.com/anomalyco/rune) interface.

- **Start.** [ScreenCaptureKit streams](src/streams.rs) keep recent frames from each active display and microphone audio in memory. [Carbon shortcuts](src/shortcuts.rs) give the [coordinator](src/engine.rs) the time of the keypress. It selects the frame visible then on the display under the pointer. The audio resampler gradually corrects for microphone clock drift.
- **Keep detail where you point.** The [focus filter](src/focus.rs) favors the pointer, recent clicks, sharp edges and small edits. During broad movement it softens distant textures and varies the frame rate. Detail returns as motion settles. cƒ draws the [ink](src/ink.rs) after filtering.
- **Encode as you go.** The [encoder](src/codec.rs) uses hardware HEVC and mono AAC at 24 kb/s. It caps the longer side at 1600 pixels and capture at 30 fps. It adjusts the video budget using the bytes already written. AVAssetWriter writes a movie fragment every two seconds.
- **Stop.** The coordinator checks that audio and video cover the stop time and excludes later screen changes. If it can't confirm the end, it marks the clip incomplete and skips the clipboard. A finished MP4 needs no further encoding.

</details>

<details>
<summary>Interruptions and incomplete clips</summary>

The [capture service](src/main.rs) recovers after display changes, screenshots, sleep and wake, or a microphone change. If a change happens during a recording, cƒ waits until the clip is saved to reconfigure.

One exception matters when unplugging a display. The microphone shares the built-in display's stream, or the main display's stream on a desktop. Disconnecting that display ends the recording early. cƒ keeps the incomplete clip.

If cƒ is killed mid-recording, the next launch lists the clip as incomplete. You can play it back up to the last two seconds.

</details>

## Building from source

The [quick start](#quick-start) builds an ad hoc signed app. macOS may ask for permissions again after a rebuild. Set `CF_SIGN_ID` to a local signing identity before running `scripts/build-app.sh` to keep the same signing identity across builds.

<details>
<summary>Checks you can run locally</summary>

These checks use synthetic inputs. They never record your screen or microphone. The recording checks need a hardware HEVC encoder and FFmpeg.

| Command | What it checks |
| --- | --- |
| `cargo test --locked --release` | Run the unit tests. |
| `scripts/verify.sh short` | Run tests and decode generated clips with FFmpeg, including a recording killed mid-write. |
| `scripts/verify.sh long` | Check that each of three 30-minute clips stays under 50,000,000 bytes and decodes correctly. Takes about eight minutes. |
| `scripts/verify.sh bench [name]` | Measure CPU, start and stop time and clip size while recording a generated screen. Writes `docs/performance/<name>.json` and redraws the chart. Takes about three minutes. |
| `scripts/verify.sh ui` | Capture window snapshots in light and dark mode. |
| `scripts/verify.sh speech` | Test the installed speech model with a synthesized voice. |

CI runs `cargo fmt`, Clippy, unit tests and an app build on macOS.

</details>

## License

[MIT](LICENSE) covers cƒ. Rune, the speech runtime, the model, and the GSAP and Inter files used by the demo film in `docs/demo/film` keep their own licenses.
