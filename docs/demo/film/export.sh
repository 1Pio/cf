#!/bin/zsh
# Render the film and write the README media into docs/media.
# Needs ffmpeg and img2webp (libwebp) on PATH. Chrome must be allowed to launch.
set -euo pipefail
cd "${0:A:h}"
media=../../media
out=out
mkdir -p $out/webp
export HYPERFRAMES_SKIP_SKILLS=1

npx --yes hyperframes@0.10.43 render --quality delivery --crf 8 --workers auto -o $out/master.mp4

# demo.mp4: H.264, yuv420p, faststart, silent
ffmpeg -v error -y -i $out/master.mp4 -an -c:v libx264 -preset veryslow -tune animation -crf 18 \
  -pix_fmt yuv420p -profile:v high -movflags +faststart $media/demo.mp4

# demo.webp: 960 wide, 15 fps, looping
ffmpeg -v error -y -i $out/master.mp4 -vf "fps=15,scale=960:-2:flags=lanczos" $out/webp/f%04d.png
img2webp -loop 0 -min_size -lossy -q 78 -m 4 -d 67 $out/webp/f*.png -o $media/demo.webp

# poster.png: ink on the page, eyes watching (13.3 s)
ffmpeg -v error -y -i $out/master.mp4 -vf "select=eq(n\,399)" -frames:v 1 $media/poster.png

# social.png: 1280x640 card composed in social.html (a plain page, snapshotted at 1920x1080, then cropped)
npx --yes hyperframes@0.10.43 snapshot social.html --at 0.5 --no-end -o $out/social
ffmpeg -v error -y -i $out/social/frame-00-at-0.5s.png -vf "crop=1280:640:0:0" $media/social.png
