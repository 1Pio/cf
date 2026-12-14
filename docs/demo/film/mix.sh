#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
if [[ "${1:-}" == --restore ]]; then
  # A fresh checkout can use the finished film without fetching source audio.
  if [[ ! -s assets/mix.m4a ]]; then
    ffmpeg -v error -i ../../media/demo.mp4 -vn -c:a copy assets/mix.m4a
  fi
  exit 0
fi
mkdir -p out/sound
node sound.mjs
ffmpeg -y -v error -ar 48000 -ac 2 -f f32le -i out/sound/film.f32 \
  -af 'volume=2.65dB,alimiter=limit=0.79:attack=4:release=80:level=false:latency=true' \
  -b:a 192k -c:a aac assets/mix.m4a
