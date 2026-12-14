# Reproducing the demo

Run `npm ci` in this directory with Node 22 or later. Use `npm run dev` to edit, `npm run check` to validate the composition, then `npm run export`. Export needs Chrome, FFmpeg, ffprobe, img2webp and zsh. If the local mix is missing, the npm scripts and export restore it losslessly from the finished MP4 using FFmpeg. For a new sound edit, run `zsh mix.sh`. This fetches the recordings with curl into the ignored output directory on first use. No service account is required.

The [timeline](assets/film.js) uses seconds. The opening keeps the input on bare paper with all four pins beside the product details. The sleeve and vinyl first appear on the MacBook display. The full line is visible at 1.10 seconds, the crumple starts at 1.45 and the F key lands at 2.64. The first recorded scroll starts at 3.64 seconds. The store, the attachment and Astra's reply use the same artwork.

## Editorial decisions

One request, one server and one thread. The incoming chat covers the defocused receipt. Both keys appear below the lifted composer. Return sends the attachment to the Linux home server. The Mac stays visible through the flight. The tower briefly lights up, then the camera returns to the same chat.

The plane's first approach clipped the wing against the top of the picture. Banking later and foreshortening earlier keeps the wing in frame. The size is printed above "30 sec video" to distinguish video length from transfer time. The final screenshot remains inline. Its own vinyl record starts the 930 ms transition to the mark.

The [M5 Pro run](../../performance/after.json) reported 261.12 KB for four seconds, 1484.24 KB for thirty seconds and 26.32 ms median from stop command to private pasteboard. Times and sizes are separate benchmark statistics. Input was synthetic. The keyboard, clipboard inspector, voice meter and accelerated thread are illustrations. The film extends the finished check by 1.2 seconds for readability. Its initial 330 ms animation and the clipboard cue retain their original timing.

## Motion and sound

The 28-second film is rendered directly at 60 fps. The key travel, paper crush, camera pull and flight use explicit event times. The fast moves integrate several poses over a short shutter interval. The page falls out of focus under the sharp notch. A single dark glass entry gives the video preview and the rounded 26 ms and 1.48 MB figures. The single attachment uses the 30-second example throughout. The spoken request illustrates an excerpt. Only the simulated clipboard delay uses the precise 26.32 ms value.

The original voice starts at 4.2 seconds. The last word ends at 8.31 seconds. The microphone stays visible as the meter settles, then the camera moves at 8.59 and the stop key lands at 9.20. The composer enters at 11.03. The music and Foley use the original source recordings. [The edit list](sound.mjs) cuts, places and mixes sources at native speed. The score skips eight beats as the composer comes into view. Percussion enters as the plane crosses between machines. The record closes on the track's own final downbeat. See the [credits](../CREDITS.md) for source licenses and the unresolved ElevenLabs commercial usage question.

## Acceptance

HyperFrames passed lint, runtime and layout in Chrome. The standalone poster and social pages trigger static snapshot warnings about composition metadata because they are stills outside the film timeline. The full MP4 and 20 fps WebP were decoded locally. Reviewed the sequence sheets, the [joins](../BEATS.md) at larger scale and the notification at phone width. The notification begins on frame 554, the first 60 fps frame after the benchmark delay.

The first motion check showed a 38-frame hold after paste and a stepping warning on the moving status. The composer now approaches as one layer and the status remains anchored while progress advances. The thumbnail is masked by the expanding field to keep its name clear of the clip icon. The keyboard macro intentionally fills the frame. The local mix measures −16.4 LUFS with a −2.2 dBTP peak.

[verify.mjs](verify.mjs) checks the four opening pins, typed line, both key contacts, the microphone by second four, file size, timing, consecutive poses in the MacBook pull, deck perspective, the editor and microphone after the final word, notch hold, clipboard contrast, key positions, both machines in the wide shot, inline video progress, corrected button, closing line, poster and benchmark labels. The full-speed MP4 is the motion reference. The muted README loop trades frame rate for its 6 MB limit.
