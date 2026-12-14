# cƒ demo film brief

The silent hero loop at the top of the README. It must make someone who has never heard of cƒ understand it within seconds, without sound, and want to try it.

## Product facts (use exactly these, invent nothing else as real)

- cƒ (Context Frame) is a tiny macOS app. **Control+F** starts recording the display under the pointer plus your voice. **Control+F** again stops. The finished MP4's file URL is on the clipboard, so **⌘V** pastes the clip into an AI conversation or a message to a person.
- While recording, **holding Control and moving the pointer draws in red**. Strokes stay three seconds after the last lift, then fade over about 0.4 s. Ink colour: `rgb(255, 33, 41)`, round caps, about 3.6 pt wide.
- The recording indicator is a pair of **eyes beside the MacBook notch**: a black shape that extends out of the notch's left edge, holding two white eyes whose black pupils follow the pointer. When you stop, the two eyes fold into a spinning ring, then the ring unfolds into a white check. (See `src/eyes.rs`: eye radius 8.3 units, pupil 5.55, centres ±10.95 apart, in a 32-unit-high notch.)
- The wordmark is the hairline serif mark in `docs/media/mark.svg` (renders "cƒ"). Never typeset "cƒ" in a font; always use the SVG.
- Measured on Apple silicon with the real encoder: a **14 second clip is 502 KB**; one minute is 1.5 MB; 30 minutes stay under 50 MB.
- It is built mainly for **GPT-6.3-Astra**, which watches the whole clip with its sound. Show the model name only as a plain text label in a generic chat panel. **No real company logos, no OpenAI marks, no imitation of ChatGPT's or any real product's interface.**
- The agent can be far away (a remote dev box). The clip is small enough that distance does not matter.

## Story (one task, start to finish)

A developer is polishing a pricing page with an AI agent. The "Start trial" button on the middle card sits too low, with the wrong padding. **Describing it in words is slow:** they type a message to the agent that grows and gets more confused ("the button on the second card, no the right edge of it, under the…"). **Turn:** they delete it and press Control+F. The eyes open at the notch and look at the pointer. They **point and speak** (captions show the words), **circle the button and draw an arrow** to where it belongs. Control+F again: the eyes spin and turn into a check. **⌘V**: the 502 KB clip drops into the agent chat. It travels far away to the agent. The agent replies with exactly the fix. **Payoff:** the button slides into place on the page (the opening image returns, changed). Lockup grows out of the eyes.

## World

- Dark, refined, calm. Ground: a deep near-black with a slight cool tone (about `#0B0D12`). Mac surfaces in macOS dark appearance. Accent: the red ink only, on a tenth of the frame or less. Secondary: macOS system blue `#0A84FF` only where real UI would use it.
- Type: Inter (bundled), sentence case, weights 430-550. Captions for speech: white, 44-52 px, one line at a time, bottom-centre of the screen area, word by word as spoken (believable speech pace), never in a pill.
- The Mac screen: a MacBook-style display with the notch, filling most of the frame, slight depth and soft light. The pricing page is a believable, finely crafted product page for a fictional product **"Tideline"** with three cards: Starter $0, Pro $24/mo (highlighted), Team $48/mo. Each card has a title, price, three feature rows with small check icons, and a button. On Pro, "Start trial" sits ~70 px too low with cramped side padding.
- The agent chat: a slim panel at the right of the screen (as if in an editor or a dedicated app), header "GPT-6.3-Astra" and a secondary line "remote dev box". Input bar at the bottom.
- Legibility: the README shows this at about 880 px wide (scale 0.46). So no UI text under 30 px at 1920×1080, captions 44 px or more, statement type 84 px or more.

## Beats (30 fps, about 28 s; adjust by action, keep the order)

1. **0.0-4.0 Wall of words.** Frame 0 already moving: the page and chat are on screen, the pointer drifts to the low button. Text types into the chat input at a believable speed and grows to three cramped lines; the camera pushes slowly toward it. One beat of hesitation: a backspace and correction.
2. **4.0-5.6 Turn.** The text is selected and deleted. Big keycaps `control` `F` press (macro), and the camera rides up to the notch: the eyes open and look down at the pointer.
3. **5.6-13.0 Show and say.** Back on the page, captions: "See this button?" → "Move it up, right under the price," → "and match the padding of the other cards." The pointer moves as the words say; holding control it **circles** the button (a rough, human loop), lifts, then draws an **arrow** to the spot under the price, then a short underline on the neighbour card's button. The eyes at the notch keep following the pointer. Ink holds, then fades as the real product does.
4. **13.0-15.5 Done.** Keycaps `control` `F` again. Camera to the notch: the eyes fold into a spinning ring, then unfold into a check. The clip appears big as a file object: **0:14 · 502 KB** (output-big, the key figure 120 px or more).
5. **15.5-19.0 Paste, far away.** `⌘` `V`: the file chip lands in the agent input and sends. Spectacle (1.5-2.5 s): the camera pulls out; the tiny 502 KB clip travels along an arc from "your Mac" to "GPT-6.3-Astra · remote dev box" far across the frame. Labels 28 px or more.
6. **19.0-24.0 The fix.** The agent's reply streams in: "Moved “Start trial” under $24/mo and matched the 32 px padding of the other cards." with a small diff chip `pricing.tsx +3 −5`. The button on the page glides into place; the page now looks right.
7. **24.0-28.0 Lockup.** Grows out of the eyes at the notch: the mark (SVG) and the claim **"Show it, say it, paste it"**, with keycaps `control` `F`. Ends on the same dark ground the film starts from, so the README loop restarts without a jump.

## Deliverables (all in the repo, paths exact)

- `docs/demo/film/`: the HyperFrames project source (HTML compositions, `package.json` with the pinned CLI, no `node_modules`, no renders). Add a `.gitignore` there for `node_modules/`, renders and caches.
- `docs/media/demo.mp4`: 1920×1080, 30 fps, H.264 (yuv420p, `+faststart`), silent, under 8 MB.
- `docs/media/demo.webp`: animated, looping, 1280 px wide (or 960 if needed for size), 15-20 fps, under 6 MB, crisp text. Also try an equivalent GIF and report both sizes.
- `docs/media/poster.png`: the poster frame, 1920×1080 (the moment with ink on the page and the eyes watching).
- `docs/media/social.png`: 1280×640 GitHub social preview, composed for that size (mark, claim, the eyes, a hint of the red ink), not a crop.
- Contact sheets and a few full-size stills for review in the scratchpad directory you are given, not in the repo.
