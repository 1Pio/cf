---
name: verify-cf
description: Verify cƒ on an Apple silicon Mac with synthetic recordings, an isolated shortcut rehearsal and optional live hardware checks.
---

# Verify Context Frame

Run from the repository root. Use a Mac with Xcode, Rust, FFmpeg and a hardware HEVC encoder. No server, port, account or API key is used. Keep recordings, output logs, local paths and signing identities out of Git.

| Surface | Drive | Inspect |
| --- | --- | --- |
| Prerequisites | `scripts/verify.sh doctor` | Tool versions and signature if built |
| Timing, pen and recovery | `scripts/verify.sh short` | Release tests, MP4 decode and track times. The generated box and arrow fade between 4.8 and 5.22 s. A synthetic stream interrupted mid-clip saves an `.incomplete.mp4` and re-arms twice. A generated recording killed mid-write still decodes |
| Attachment budget | `scripts/verify.sh long` | Each mixed and continuous synthetic file decodes under 50,000,000 bytes with both tracks at zero and 1800 seconds |
| Speech | `scripts/verify.sh speech` | A generated phrase about a blue button, written via the local journal. Requires the optional model installed beforehand |
| Light and dark windows | `scripts/verify.sh ui` | Generated access, permission recovery, preferences, activation, empty, populated, settings and transcript views with the cƒ mark. Tooling is excluded from the normal app |
| First launch | Isolated setup check below | Activation requires a press and waits for the recorder |
| Shortcut and library | Rehearsal below | Ready, Recording, Saving and Ready again, plus a playable checkerboard |
| Self-exclusion | Window check below | A private pasteboard URL, an accessory app and excluded windows before and after reopening |
| Live display and microphone | Explicit hardware check below | Actual media coverage, elapsed time, size and permissions |

## Isolated setup check

With permission to open the real microphone and display streams, quit any existing cƒ process, create the parent `artifacts` directory and run `open -n "dist/cƒ.app" --args --live-setup "$PWD/artifacts/welcome-$(date +%s)"`. This uses a fresh library with automatic copy and transcription disabled. OS permissions still belong to the app. Do not reset them. Verify the welcome page comes first, **Not now** leaves capture off, and **Set up recording** returns to the welcome screen. Grant the requested access, check the native switch and both menus, and go back and forward. Titles and primary actions should stay level. Choose **Activate** and verify that the library appears after readiness. The setup check exits after 120 seconds. It does not save a clip unless you also use the recording shortcut. Follow the live check cleanup below if you do. Verify an already configured library still opens directly with its prior preferences.

## Interruptions and resting

Capture must survive routine system events without a person. In a rehearsal or live session, check that the status moves through **Reconnecting** back to **Ready** after a display mode change, a system screenshot (Cmd+Shift+4), unplugging a display or switching the default microphone, and that a clip in progress is saved, never lost. Unplugging a display that is not being recorded lets the clip finish normally. Stopping cƒ from the system's screen sharing menu saves any clip and turns capture off; another app holding Ctrl+F shows an error until **Try again**. Locking the screen, display sleep and fast user switching show **Paused** and release the microphone (the orange indicator disappears and `pmset -g assertions` no longer lists a `BuiltInMicrophoneDevice` sleep assertion). Unlocking re-arms within about two seconds. A crash or `kill -9` during a clip leaves a `.partial.mp4` that the next launch lists as incomplete and plays up to its last two seconds. One killed in its first two seconds has no playable fragment and stays hidden until it expires.

## Rehearsal

Quit any existing cƒ instance from its Settings to free the shortcuts. Build via `scripts/build-app.sh`, choose a new directory and run the following.

```sh
mkdir -p artifacts
open -n "dist/cƒ.app" --args --rehearse "$PWD/artifacts/keys-$(date +%s)"
```

Confirm **Synthetic input only**. This path supplies a generated checkerboard and tone without opening the camera, microphone or display streams. It still samples pointer position and Control for annotations. It disables clipboard delivery and transcription initially. Press Ctrl+F. Release Control, then hold it again and move the pointer. Lift and resume during the fade. Check that separate strokes return together, without a connecting line, and the eyes only squint on click. Stop with Ctrl+F. Check the total after each finished clip. With enough clips to scroll, check that only edges with more content fade. Select the circular play button to open Quick Look and check the pen over the grid. Close the library and reopen with Ctrl+Shift+F. Quit via Settings. Check the new MP4 using `ffprobe -v error -show_streams FILE`. A physical shortcut pressed with another app in front is a separate check from input delivered to the cƒ window.

## Window check

Quit cƒ first. Run `open -n -W --stdout "$PWD/artifacts/windows.log" "dist/cƒ.app" --args --check-windows "$PWD/artifacts/verify.EXAMPLE/pen-7.mp4"` with the actual absolute synthetic movie path from the short run. Check for `window check passed` in the log. This opens the library, native preview and eyes, checks selected window metadata through ScreenCaptureKit and quits. macOS can require screen access. It does not record pixels or microphone data. This checks filter membership, not the visual appearance of a real recording.

## Explicit hardware check

Only with permission to record the display and room. Quit cƒ, move the pointer to the desired display and clear private content. Run `open -n -W --stdout "$PWD/artifacts/live.log" --stderr "$PWD/artifacts/live.err" "dist/cƒ.app" --args --live-check`. This opens real streams and records automatically for about four seconds after readiness. It bypasses the normal start key. It uses neither pasteboard nor speech recovery. Inspect only metadata unless content review was authorized. Check timestamps, both tracks, full decode and finalization status. Verify the process has quit. Move the new test file in `~/Library/Application Support/Context Frame/Hardware Check` to Trash after checking. This directory is separate from the normal library and has no automatic retention.

For real shortcuts with the library visible, use `open -n -W --stdout "$PWD/artifacts/keys.log" "dist/cƒ.app" --args --live-keys "$PWD/artifacts/hardware-$(date +%s)"` with the same permission. Use a new directory. This arms the hardware, starts and stops only on Ctrl+F, and exits after 45 seconds with an automatic stop if needed. It disables automatic copy and speech. Verify Ready, Recording and Saved in the window, and check key interval, file availability and window exclusion in the log. A uniform bright backdrop behind the library and top of the display makes it possible to check both regions for dark panel pixels in each decoded picture. Test physical presses from another app separately. Move all the resulting live MP4s to Trash after checking. Never commit recordings.

Keep synthetic evidence under ignored `artifacts/`. Move only the identified test outputs to Trash when finished with them. Never touch other recordings. Development signing and ad hoc signing can have different macOS permissions.
