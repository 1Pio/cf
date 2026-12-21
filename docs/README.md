# Notes

Practical details behind the [README](../README.md). For architecture, signing and checks, see [development](development.md). For how the numbers are measured, see [performance](performance/).

## Permissions and the macOS indicators

On first launch, choose **Allow access**, approve the screen recording and microphone prompts, then choose **Activate** and wait for **Ready**.

While cƒ is ready, it keeps the displays and microphone open, so the macOS recording indicators stay on. The rolling buffer stays in memory. Nothing is saved until you press **Control+F**. Capture pauses and releases the microphone when the screen locks, the displays sleep or another user is active.

Check the display before sharing. Notifications and other apps on the recorded display can appear, and the microphone can pick up nearby speakers.

## Bluetooth headset audio

If your headset is the default input, macOS switches it to call quality while the microphone is open, even when cƒ is just waiting. Choose the built-in microphone as the default input to keep music at full quality.

## Shortcut conflict

While capture is ready, cƒ holds **Control+F**. In text fields it normally moves the cursor forward. Turn off **Keep capture ready** to give it back to other apps. If another app already holds it, cƒ shows an error until you choose **Try again**.

## Playing clips

Any Mac or iPhone can play the HEVC clips. Other players need HEVC support.

## Interruptions and incomplete clips

The [capture service](../src/main.rs) recovers after display changes, screenshots, sleep and wake, or a microphone change. If a change happens during a recording, cƒ waits until the clip is saved to reconfigure.

One exception matters when unplugging a display. The microphone shares the built-in display's stream, or the main display's stream on a desktop. Disconnecting that display ends the recording early. cƒ keeps the incomplete clip.

If cƒ can't confirm that audio and video cover the stop time, it marks the clip incomplete and skips the clipboard. If cƒ is killed mid-recording, the next launch lists the clip as incomplete. You can play it back up to the last two seconds.

## Transcription

`scripts/setup-speech.sh` installs the pinned [Cohere Transcribe 2 Q8_0 model](https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF) and [CrispASR runtime](https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59), each checked against a pinned SHA-256 digest. cƒ then transcribes clips locally in the background.

Unfinished work resumes on launch. Until a chunk becomes text, its audio can remain in the clip's `.speech` directory up to the earlier retention deadline.

## Third-party licenses

[MIT](../LICENSE) covers cƒ. [Rune](https://github.com/anomalyco/rune), the speech runtime, the model, and the GSAP and Inter files used by the demo film in [demo/film](demo/film/) keep their own licenses. See also the demo's [credits](demo/CREDITS.md).

## More

- [Development](development.md): architecture, signing, checks and CI.
- [Performance](performance/): benchmark, results, clip sizes and long recordings.
- [Verification guide](../.agents/skills/verify-cf/SKILL.md): rehearsal, window and live hardware checks.
- [Security](../SECURITY.md): report issues privately.
