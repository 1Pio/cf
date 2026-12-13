#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
cargo build --locked --release
app="dist/cƒ.app"
mkdir -p "$app/Contents/MacOS"
cp packaging/Info.plist "$app/Contents/Info.plist"
install -m 755 target/release/context-frame "$app/Contents/MacOS/context-frame"
codesign --force --timestamp=none --options runtime --sign "${CF_SIGN_ID:--}" --entitlements packaging/entitlements.plist "$app"
codesign --verify --strict "$app"
echo "$PWD/$app"
