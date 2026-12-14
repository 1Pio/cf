#!/bin/zsh
# Requires npm ci, FFmpeg, img2webp and Chrome. To rebuild the mix from
# the local ElevenLabs take and score, run zsh mix.sh before exporting.
set -euo pipefail
cd "${0:A:h}"
zsh mix.sh --restore
media=../../media
out=out
mkdir -p $out
export HYPERFRAMES_SKIP_SKILLS=1
hf=node_modules/.bin/hyperframes
$hf render --fps 60 --quality delivery --crf 8 --workers 6 -o $out/master.mp4

# Use the original AAC mix, avoiding an extra audio generation in the master.
# Two passes reserve bits for the paper mesh, key travel and rapid pans.
for pass in 1 2; do
  dest=$out/demo.mp4
  if [[ $pass == 1 ]]; then dest=$out/first-pass.mp4; fi
  ffmpeg -v error -y -i $out/master.mp4 -i assets/mix.m4a -map 0:v:0 -map 1:a:0 \
    -pass $pass -passlogfile $out/film -c:a copy -c:v libx264 -preset slow -b:v 1510k \
    -pix_fmt yuv420p -profile:v high -movflags +faststart -t 28 -f mp4 "$dest"
done
(( $(wc -c < $out/demo.mp4) < 8000000 ))

# Only the README loop gets an extra half-second turn. The opening page
# slides back over the vinyl label and meets frame zero at rest.
encode_webp() {
  local width=$1 quality frame
  shift
  local dir=$(mktemp -d "$out/webp-${width}.XXXXXX")
  ffmpeg -v error -y -i $out/master.mp4 -filter_complex \
    "[0:v]fps=20,scale=$width:-2:flags=lanczos,split[main][head];[head]trim=end_frame=1,loop=loop=10:size=1:start=0,setpts=PTS+28/TB[page];[main]tpad=stop=11:stop_mode=clone[base];[base][page]overlay=x=0:y='H*(1+cos(PI*min(1,max(0,(t-27.98)/0.52))))/2':enable='gte(t,28)'" \
    -frames:v 571 $dir/f%04d.png
  local -a frames
  for frame in $dir/f*.png; do
    frames+=(-d 50 "$frame")
  done
  for quality in "$@"; do
    img2webp -loop 0 -min_size -lossy -q $quality -m 4 "${frames[@]}" -o $out/demo.webp
    (( $(wc -c < $out/demo.webp) < 6000000 )) && return 0
  done
  return 1
}
encode_webp 880 49 41 || encode_webp 800 47 39
$hf snapshot poster.html --at 0.5 --no-end -o $out/poster
cp $out/poster/frame-00-at-0.5s.png $out/poster.png
node verify.mjs --staged
$hf snapshot social.html --at 0.5 --no-end -o $out/social
ffmpeg -v error -y -i $out/social/frame-00-at-0.5s.png -vf "crop=1280:640:0:0" $out/social.png
cp $out/demo.mp4 $out/demo.webp $out/poster.png $out/social.png $media/
wc -c $media/demo.mp4 $media/demo.webp $media/poster.png
node verify.mjs
