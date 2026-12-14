#!/bin/zsh
# Run npm ci first. Requires ffmpeg, img2webp and headless Chrome.
set -euo pipefail
cd "${0:A:h}"
media=../../media
out=out
mkdir -p $out
export HYPERFRAMES_SKIP_SKILLS=1
hf=node_modules/.bin/hyperframes

$hf render --quality delivery --crf 8 --workers auto -o $out/master.mp4

# Keep the sharpest encode within the README budget.
for crf in 18 20 22 24; do
  ffmpeg -v error -y -i $out/master.mp4 -an -c:v libx264 -preset slow -tune animation -crf $crf \
    -pix_fmt yuv420p -profile:v high -movflags +faststart $out/demo.mp4
  (( $(wc -c < $out/demo.mp4) < 8000000 )) && break
done
(( $(wc -c < $out/demo.mp4) < 8000000 ))

# Use a fresh frame set on each run so shortening the film never appends stale frames.
# Alternating 67/66/67 ms keeps the loop in sync with the 30 fps master.
encode_webp() {
  local width=$1 quality frame i=0
  shift
  local dir=$(mktemp -d "$out/webp-${width}.XXXXXX")
  ffmpeg -v error -y -i $out/master.mp4 -vf "fps=15,scale=$width:-2:flags=lanczos" $dir/f%04d.png
  local -a frames
  for frame in $dir/f*.png; do
    # Lossy delta frames can retain shadows of the bezel on the flat
    # title background. Switch to lossless just for the lockup.
    if (( i == 367 )); then frames+=(-lossless); fi
    if (( i == 409 )); then frames+=(-lossy); fi
    frames+=(-d $(( i % 3 == 1 ? 66 : 67 )) "$frame")
    (( ++i ))
  done
  for quality in "$@"; do
    img2webp -loop 0 -min_size -lossy -q $quality -m 4 "${frames[@]}" -o $out/demo.webp
    (( $(wc -c < $out/demo.webp) < 6000000 )) && return 0
  done
  return 1
}
encode_webp 1280 76 71 || encode_webp 960 78 72 65 58 50

# The stills are plain pages. HyperFrames snapshots them in a 1920x1080 viewport.
for name in poster social; do
  $hf snapshot $name.html --at 0.5 --no-end -o $out/$name
done
ffmpeg -v error -y -i $out/social/frame-00-at-0.5s.png -vf "crop=1280:640:0:0" $out/social.png
cp $out/poster/frame-00-at-0.5s.png $out/poster.png
cp $out/demo.mp4 $out/demo.webp $out/poster.png $out/social.png $media/
wc -c $media/demo.mp4 $media/demo.webp $media/poster.png $media/social.png
