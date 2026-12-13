# cƒ · Context Frame

Press **Control+F** to show someone what you see and tell them what matters. Press it again and paste one MP4 into a conversation. The name pairs the context in your voice with the frame you're pointing at.

cƒ is a macOS accessory app written in Rust with a small [Rune](https://github.com/anomalyco/rune) library. It has no Dock icon or menu bar item. The intended viewer can be a multimodal agent or a person.

## First recording

1. Open cƒ and choose **Allow access**. Approve the microphone and screen recording prompts. Review automatic copying and retention, then choose **Next** and **Activate**. If access was denied, use **System Settings** on the welcome screen, then **Try again**. Reopen cƒ if macOS requires it. Existing installations keep their capture preference.
2. Wait for **Ready**. Point at the display you want to record. Press **Control+F** and release both keys. The eyes beside the notch indicate recording. On other displays, look for a small black pill. Clicking it makes the eyes squint.
3. Hold **Control** and move the pointer to draw in red. Lift to start another stroke. The whole sketch stays for three seconds after the last lift and then fades. Pressing again during the fade restores it. The ink stays anchored to the display when a page scrolls.
4. Press **Control+F** again. A spinner confirms the request. A check means cƒ has finished the file and, by default, put its file URL on the pasteboard. Paste in an app that accepts files. An error indicator means to check the library.
5. **Control+Shift+F** or reopening cƒ brings up recent clips, floating Quick Look, copy actions, transcripts and settings. Closing the window releases the renderer. To stop the service, use **Quit cƒ** in Settings.

**While armed, macOS keeps the default microphone and all active displays in use**, even between clips. This is off on first launch. Expect the system privacy indicators. The short rolling buffer lives in memory. cƒ does not save idle media. Control+F overrides other uses of that shortcut while ready. Switch off Keep capture ready to release it. The system audio track is excluded. A microphone can still hear speakers in the room.

## Local data

The private library is in `~/Library/Application Support/Context Frame`. Clips contain your chosen display, its cursor, annotations and microphone. Other applications and notifications on that display can appear. ScreenCaptureKit excludes cƒ as an application, including its library, floating preview and notch panel. The pen is composited separately. Nothing in the recorder sends the result anywhere. Other apps or OS features can read or sync the pasteboard. Review sensitive clips before sharing.

The library loads small previews into memory for visible recordings and releases them when you close the window. The lifetime total in `recordings.json` stores just a count and the latest timestamp. It starts with distinct recordings still represented by a video or transcript and survives cleanup.

By default, media moves to the system Trash after five days and transcript text after 35 days. Cleanup runs at launch, hourly while running and after retention changes. This also affects existing clips. Emptying Trash, copies outside the library and remote recipients are outside cƒ's control.

Local speech recovery is enabled by default. Install the model once with `scripts/setup-speech.sh`. It downloads a checksum-pinned [Cohere Transcribe 2](https://huggingface.co/CohereLabs/cohere-transcribe-2.0) [Q8_0 model](https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF) and a [CrispASR runtime](https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59) for Apple silicon. Allow about 2.4 GB of disk space. The app and checkpoint worker are Rust. Inference runs in this separate C++/Metal dependency at background priority.

The first checkpoint window closes within eight seconds of audio. Later windows hold up to 25 seconds. A short final window closes when you stop. The worker journals quarter-second blocks, retries unfinished work on launch and replaces each successful chunk with text. Failed or missing installations can leave private audio pending in the clip's `.speech` directory until the earlier retention deadline. Switching off transcription stops new journals. Existing jobs can still complete. A crash can cost the newest speech, and recognition can make mistakes. A transcript preserves no visual context.

## How the capture path works

* [Streams](src/streams.rs) prepares one [ScreenCaptureKit](https://developer.apple.com/documentation/screencapturekit/capturing-screen-content-in-macos) stream per active display and one default microphone. cƒ requires its own application identity for exclusion. It keeps up to three recent surfaces per display and roughly half a second of microphone PCM in the coordinator.
* [Shortcuts](src/shortcuts.rs) registers the two shortcuts with Carbon. [The coordinator](src/engine.rs) selects the display under the pointer, starts on the frame visible at the key timestamp and cuts microphone packets on a 16 kHz sample grid. It delays committing the tail while capturing continues. Stop waits for audio coverage and either a subsequent image, a timestamped idle event or a matching, time-checked still. Later screen pixels are excluded. An unconfirmed tail after 1.5 seconds is marked incomplete and never automatically copied. Changing devices can interrupt a clip.
* Microphone packets share one 16 kHz sample clock. The resampler tracks device drift gradually through its sinc phase and restarts on real interruptions. At 48 kHz, independently rounding the time of each 512-frame packet could previously drop one sample and insert silence every 32 ms. The fix leaves the AAC target unchanged at 24 kb/s.
* [Focus](src/focus.rs) samples a 32-pixel grid. The cursor, recent clicks, high-contrast edges and small local edits preserve more detail. During broad movement it softens distant texture with smoothly interpolated weights, varies frame cadence and restores detail as movement settles. The [pen](src/ink.rs) is drawn after filtering. This is a heuristic. It cannot know which detail a viewer will care about.
* [Encoding](src/codec.rs) uses real-time hardware HEVC, mono AAC and AVAssetWriter. The longer side is capped at 1600 pixels and capture at 30 fps. No frame reordering or post-recording transcode. cƒ budgets from actual compressed packet bytes, adjusts the target as the clip grows and requests a [rolling data-rate limit](https://developer.apple.com/documentation/videotoolbox/kvtcompressionpropertykey_dataratelimits). The encoder can also apply [spatial adaptive quantization](https://developer.apple.com/documentation/videotoolbox/kvtcompressionpropertykey_spatialadaptiveqplevel) where supported.

## Measuring the 50 MB target

Fifty million bytes over 30 minutes leaves roughly 222 kb/s for both tracks and the container. cƒ targets 40 MB of video with room for 24 kb/s speech, tables and rate variation. It favors short clips early. The budget is a target, not a guarantee. Dense motion can lose detail or frames. Clips that exceed the target are preserved with a warning. Longer recordings can exceed it. HEVC requires a compatible recipient.

One Apple silicon run of the generated 1600 × 900 fixtures produced the following results. Each file includes a tone. The mixed workload alternates a static high-contrast grid, cursor gestures and five seconds of scrolling per minute. Continuous scroll moves the grid and color texture throughout. Finalization measures only the writer tail, excluding the wait for device samples, the pasteboard and UI.

| 30-minute fixture | Codec | MP4 size | Finalization |
| --- | --- | ---: | ---: |
| Mixed | HEVC | 38.69 MB | 5.8 ms |
| Mixed | H.264 | 44.38 MB | 8.6 ms |
| Continuous scroll | HEVC | 44.90 MB | 13.4 ms |

Both tracks in the HEVC runs started at zero and lasted 1800 seconds. These accelerated inputs test file size and timestamps. They do not measure physical shortcut latency, arbitrary footage, speech intelligibility or an agent's ability to read small text. The HEVC choice reflects the two hardware codecs compared here. Software AV1 and an offline second pass were not benchmarked. An offline pass would put duration-dependent work after stop. FFmpeg is used for verification only.

### Short live check

On the same Mac, two Ctrl+F events delivered to the visible cƒ window requested a 5.625215 s capture. The resulting 1600 × 1040 MP4 was available 49.6 ms after the stop event with automatic copy and transcription disabled. HEVC and AAC started at zero and ended at 5.625217 s and 5.625188 s respectively. A second stress case with only 4.6 ms between events produced one video picture and a decodable AAC track. These are individual measurements, not latency guarantees.

A bright solid-color window was placed behind the library and a strip of the same color behind the notch extension. The decoded regions retained that color without dark panel or bright eye pixels in every frame checked. The separate Quick Look check verified window exclusion metadata. A physical global shortcut while another application has focus, multi-monitor hardware and remote attachment playback still need separate qualification.

## Build and verify

Use an Apple silicon Mac, macOS 15 or later, Xcode and a recent Rust stable toolchain. The development checks used macOS 27.2, Rust 1.100 and an Apple hardware encoder. Older OS versions have not been qualified.

```sh
scripts/build-app.sh
scripts/setup-speech.sh
open "dist/cƒ.app"
```

The build defaults to ad hoc signing. Set `CF_SIGN_ID` to a local signing identity for stable permission attribution across rebuilds. The build does not notarize, publish, install a login item or bundle model weights. Distributing outside a development machine needs separate signing and distribution work.

`scripts/verify.sh short` runs the tests, makes a local app and checks generated clips with FFmpeg and ffprobe. Use `long` for the half-hour workloads or `speech` for a synthesized sentence and the installed model. Run `scripts/verify.sh ui` for light and dark sample windows. See the [verification guide](.agents/skills/verify-cf/SKILL.md) for isolated shortcut rehearsal and explicit hardware checks.

[MIT](LICENSE) covers the cƒ source. Upstream libraries, the runtime and the separately installed model retain their own licenses.
