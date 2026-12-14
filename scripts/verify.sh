#!/bin/sh
# Only generated content. No device access, login, or general pasteboard.
set -eu
umask 077
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
case ${1:-short} in
    doctor)
        uname -sm
        rustc --version
        xcrun --show-sdk-version
        command -v ffmpeg
        command -v ffprobe
        if [ -e 'dist/cƒ.app' ]; then codesign --verify --strict 'dist/cƒ.app'; fi
        exit 0 ;;
    ui)
        mkdir -p artifacts
        out=$(mktemp -d "$PWD/artifacts/ui.XXXXXX")
        cargo build --release --locked --features snapshots
        for theme in light dark; do
            for page in setup denied options ready empty library settings transcript; do
                target/release/context-frame --snapshot "$page" "$theme" "$out/$page-$theme.png"
                test -s "$out/$page-$theme.png"
            done
        done
        echo "Synthetic window snapshots in $out"
        exit 0 ;;
    bench)
        # Synthetic input through the real encoder, writer and a private
        # pasteboard. Writes docs/performance/NAME.json and chart.svg.
        CF_BENCH_DIR=docs/performance CF_BENCH_NAME="${2:-current}" \
            cargo test --locked --release bench::end_to_end -- --ignored --nocapture
        exit 0 ;;
    short|long|speech) ;;
    *) echo "Usage: $0 [doctor|short|long|speech|ui|bench [name]]" >&2; exit 2 ;;
esac
cargo test --locked --release
# Synthetic streams with the hardware encoder: an interruption mid-clip.
cargo test --locked --release interrupted_streams -- --ignored
scripts/build-app.sh
mkdir -p artifacts
out=$(mktemp -d "$PWD/artifacts/verify.XXXXXX")
printf 'Synthetic output in %s\n' "$out"
exercise(){
    movie="$out/$1-$2.mp4"
    target/release/context-frame --exercise "$movie" "$2" "$1"
    test "$(stat -f %z "$movie")" -lt 50000000
    ffprobe -v error -of csv=p=0 -show_entries stream=codec_name,start_time,duration "$movie" |
    awk -F, -v seconds="$2" '
        $1=="aac" { audio++ }
        $1=="hevc" || $1=="h264" { video++ }
        $2!=0 || $3<seconds-0.001 || $3>seconds+0.001 { bad=1 }
        END { exit (bad || audio!=1 || video!=1 || NR!=2) }'
    ffmpeg -v error -xerror -i "$movie" -f null -
}
case ${1:-short} in
    short)
        exercise still 2
        exercise pen 7
        # Kill a long encode mid-write. Fragments must keep the head playable.
        target/release/context-frame --exercise "$out/killed.mp4" 1800 motion &
        sleep 2
        kill -9 $! 2>/dev/null || true
        wait $! 2>/dev/null || true
        ffprobe -v error -of csv=p=0 -select_streams v -show_entries stream=duration "$out/killed.mp4" |
            awk '{ exit !($1 >= 2) }'
        ffmpeg -v error -xerror -i "$out/killed.mp4" -f null - ;;
    long)
        exercise hevc 1800
        exercise motion 1800
        exercise h264 1800 ;;
    speech)
        say -o "$out/voice.aiff" 'Please move the blue button to the left and change the title to Context Frame.'
        ffmpeg -v error -i "$out/voice.aiff" -ac 1 -ar 16000 -f s16le "$out/voice.pcm"
        CF_TEST_PCM="$out/voice.pcm" cargo test --locked --release installed_q8 -- --ignored --nocapture ;;
esac
