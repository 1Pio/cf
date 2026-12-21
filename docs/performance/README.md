# Performance

How the numbers in the [README](../../README.md) are measured. Architecture and the other checks are in [development](../development.md), practical notes in [docs](../README.md).

One benchmark measures what a recording costs: CPU while recording, time from the stop command to a clip on the clipboard, time to start, and file size. Run it with:

```sh
scripts/verify.sh bench   # adds current.json and redraws chart.svg
```

Give a name to keep a result, for example `scripts/verify.sh bench after` to replace [after.json](after.json).

It takes about three minutes and needs a Mac with a hardware HEVC encoder. CPU varied by up to 1.5 points between runs here, and stop time by several milliseconds. Compare runs made on the same machine.

## Results

Apple M5 Pro, macOS 27.2.1. Each build ran three times, alternating with the other. The chart, [before.json](before.json) and [after.json](after.json) hold the middle run by CPU. The table gives the range across all three.

![CPU while recording and stop time, before and after](chart.svg)

| Three runs each | Before | After |
| --- | ---: | ---: |
| **CPU while recording, % of one core** | **13.8 to 15.3** | **6.9 to 7.8** |
| Focus filter | 9.5 to 10.9 | 2.9 to 3.7 |
| Rest of cƒ | 0.9 to 1.0 | 0.5 to 0.7 |
| Apple media frameworks | 3.2 to 3.6 | 3.2 to 3.5 |
| **Stop command to clip on the clipboard, median ms** | **27.4 to 34.3** | **24.8 to 28.0** |
| Stop, 95th percentile ms | 47.2 to 53.6 | 36.3 to 50.5 |
| Encode last frame, median ms | 6.7 to 11.4 | 4.7 to 6.5 |
| Start command to recording, median ms | 26.3 to 36.6 | 22.5 to 26.8 |
| 4-second clip | 264 to 266 KB | 259 to 261 KB |
| 30-second clip | 1482 to 1489 KB | 1484 to 1496 KB |

Stop time is the sum of five steps, and the chart stacks the median of each: waiting for the last audio and video samples, encoding the last frame, finishing the MP4, publishing it to the library, and writing it to the pasteboard. Waiting includes the next video frame after the stop time. Only the last-frame step depends on the filter. Clip sizes move with the timing of each run. The encoded output itself did not change (see below).

## What changed

The [focus filter](../../src/focus.rs) keeps detail near the pointer and softens distant moving texture before the encoder sees it. It accounted for about 70% of cƒ's CPU. Four changes removed most of that cost.

- **Repeated offers are answered from memory.** The capture loop offers the same frame again until the filter takes one. The filter remembers the frame it last declined and returns the same answer without reading the pixels again.
- **Each accepted frame is read once.** The analysis visits samples in memory order, and the filter reuses them for the next comparison instead of reading the frame again.
- **Output frames are recycled** from a pool instead of being allocated for every picture.
- **Most pixels are copied, not blended.** Rows are handled in runs between tile centres. A run where nothing is softened is copied. A 2×2 block of identical pixels is written once. About 1% of blocks need the full blend.

Separately, audio now reaches the AAC encoder in batches of at least 1024 samples, its own frame size, rather than in every 10 ms packet. Any remainder is sent when the clip ends. That cut the encoder thread from 0.7 to 0.8% of one core to 0.3 to 0.4%.

### Same output

- Old and new filter compared bit for bit on 900 generated offers at each of 1280×720, 1600×1040 and 902×586. The offers include repeats, pointer movement, clicks, pen pressure, ink and forced frames. All 833 outputs at each size matched, including 598 that the filter or ink had changed.
- `cf --exercise` clips (motion, pen, still) from `main` and from this build have byte-for-byte identical audio. Every decoded video frame matches, and the files are the same size. Only the first video packet's encoder metadata differs, and it also differs between two runs of `main`.

### Why not under 5%

At about 7% of one core, the rest is spread thin:

- The filter now spends most of its time reading each frame once and writing it once. Going further means hand-written vector code.
- About 1.2 to 2.5% is a Core Media queue converting each frame's colour for the encoder. Pool frames backed by IOSurface move that conversion to hardware and save about 0.6%, but the hardware rounds colour differently: about 0.6 to 1.0 dB lower PSNR against the filter's output. cƒ keeps the exact path.
- The MP4 writer and the AAC encoder take 0.3 to 0.4% each.

The output comparisons above, the IOSurface test, the block count and the core placement come from one-off experiments made during this work. They are not part of the benchmark.

## What is real and what is synthetic

The benchmark drives the real recording pipeline:

- the capture worker and focus filter
- the hardware HEVC encoder and AAC encoder
- the MP4 writer
- the speech journal
- publishing to a library in a temporary folder
- writing the file to a private pasteboard

The input is generated so that nothing on screen is captured:

- **Screen:** 45 frames of text scrolling 6 px per frame over a checkerboard, 1280×720 at 30 frames per second. Continuous scrolling keeps the filter busy on every frame. A real screen is often still, and the filter then skips most of its work.
- **Pen:** the built-in example ink is drawn for two of every five seconds.
- **Audio:** a tone in 10 ms packets.
- **Pointer:** fixed in the centre.
- **Clips:** twenty 4-second clips measure start and stop. One 30-second clip measures CPU between 3 s after its start and 3 s before its end.

Not measured:

- ScreenCaptureKit and the microphone
- the hotkey and the menu bar app's main thread
- transcription, which runs after the clip is saved
- displays larger than 1280×720; Retina displays are captured at up to 1600 px wide

**CPU** is the process's user and system time over the 24-second window, minus the threads that generate the input. It is shown as a share of one core. Ordinary thread names attribute it: `capture` is the worker, the filter's own CPU time is counted on that thread, and `com.apple.*` threads are listed by name in the JSON. In profiles on this machine the worker mostly ran on efficiency cores.

No real recording was measured, because that would capture a real screen.

## README numbers

- **Stop to clipboard, 26 ms:** the median of the middle run in [after.json](after.json) (26.32 ms). It includes the clipboard write, unlike the writer timings below.
- **Recording CPU, 7%:** the same run, under a continuously scrolling synthetic screen. See [what is real and what is synthetic](#what-is-real-and-what-is-synthetic).
- **Idle memory, 65 MB:** from a one-off check, see [idle use](#idle-use). It is not part of the benchmark.

## Clip sizes

| Recording | MP4 size |
| --- | ---: |
| 14 seconds of talking and drawing | 502 KB |
| 1 minute | About 1.5 MB |
| 5 minutes of mixed activity | 6.4 MB |

The benchmark's 30-second clip is also about 1.5 MB, twice that rate, because its screen scrolls on every frame.

cƒ targets under 50 MB for 30 minutes. Dense motion can cost detail or frames, and the file can still exceed the target. cƒ keeps oversized clips and shows a warning.

## Long recordings

`scripts/verify.sh long` generates a grid and a tone. The mixed recordings alternate still frames, pointer gestures and scrolling. The continuous scroll keeps the grid and texture moving.

| 30-minute synthetic recording | MP4 size | Time to finish writing |
| --- | ---: | ---: |
| Mixed, HEVC | 39.08 MB | 24.1 ms |
| Mixed, H.264 | 44.77 MB | 6.4 ms |
| Continuous scroll, HEVC | 45.42 MB | 9.6 ms |

The last column measures only the writer's final step, not the full stop to clipboard. In a separate live check on an earlier build, 49.6 ms elapsed from pressing **Control+F** to the finished file. Clipboard copying and transcription were off.

## Idle use

Ready and idle on a Mac with two displays, cƒ used about 1.5% of one CPU core and 65 MB of memory. This was a one-off live check, not part of the benchmark.
