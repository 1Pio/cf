#!/bin/sh
# Install only the optional speech dependency. Never send media to the network.
set -eu
umask 077
[ "$(uname -sm)" = "Darwin arm64" ] || { echo "Requires an Apple silicon Mac." >&2; exit 1; }
root=${1:-"$HOME/Library/Application Support/Context Frame"}
mkdir -p "$root/models"
cd "$root/models"

verify() {
    printf '%s  %s\n' "$2" "$1" | shasum -a 256 -c -
}

fetch() {
    if [ -f "$1" ]; then
        verify "$1" "$2"
        return
    fi
    curl --proto '=https' --proto-redir '=https' -fSL --retry 4 -C - -o "$1.part" "$3"
    verify "$1.part" "$2"
    mv -n "$1.part" "$1"
}

# https://github.com/CrispStrobe/CrispASR/releases/tag/v0.8.59
runtime=crispasr-0.8.59
archive=crispasr-macos-arm64
if [ ! -d "$runtime" ]; then
    fetch "$archive.tar.gz" ca9f6356d01b288672d8ab2c7ecedbd8b7e87f2ed03ea31ed1aed735652dba08 \
        "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.59/$archive.tar.gz"
    stage=$(mktemp -d .runtime.XXXXXXXX)
    tar -xzf "$archive.tar.gz" -C "$stage" --strip-components 1 \
        "$archive/crispasr" "$archive/libc2pa_c.dylib" "$archive/LICENSE" "$archive/THIRD_PARTY_NOTICES.txt"
    mv -n "$stage" "$runtime"
fi
verify "$runtime/crispasr" 82783b626ff07907a2c9c5fe23a422d35e6eb40588402da411619426716d2b86
verify "$runtime/libc2pa_c.dylib" 4e8fb55c1db2cf13ac5445dcd3e406112a8e920232a49378a63b53da07237d17

# The full Cohere Transcribe 2 model, Q8_0, Apache-2.0.
# https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF
name=cohere-transcribe-2-q8_0.gguf
fetch "$name" 4f9e7fa9b5af1f4f993d6984f2218ffa38502a8578dc821f99aecefbea561820 \
    "https://huggingface.co/cstr/cohere-transcribe-2.0-GGUF/resolve/22225efed010d41d55c7b6e188111088fab07be4/$name"
echo "Cohere Transcribe 2 Q8 is ready for offline use."
