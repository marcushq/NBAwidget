#!/bin/bash
# Builds "NBA Widget.app" for both kinds of Macs, on a Mac: mac/bundle.sh
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
targets="aarch64-apple-darwin x86_64-apple-darwin"
for target in $targets; do cargo build --release --locked --target "$target"; done
app="target/mac/NBA Widget.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create $(for target in $targets; do echo "target/$target/release/NbaWidget"; done) -output "$app/Contents/MacOS/NbaWidget"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/VERSION/$version/" mac/Info.plist > "$app/Contents/Info.plist"
cp mac/NbaWidget.icns "$app/Contents/Resources/"
codesign --force --sign - "$app" # Macs with Apple chips only run signed programs; this signature names nobody
ditto -c -k --keepParent "$app" target/mac/NbaWidget-mac.zip
