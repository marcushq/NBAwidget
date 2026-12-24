#!/bin/bash
# Builds "NBA Widget.app" for both kinds of Macs, on a Mac: mac/bundle.sh
# With "public" after it: "BallTaskbar.app", the edition without logos; see src/brand.rs.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=11.0
name="NBA Widget" id=NbaWidget features=""
if [ "${1:-}" = public ]; then name="BallTaskbar" id=BallTaskbar features="--features public"; fi
targets="aarch64-apple-darwin x86_64-apple-darwin"
for target in $targets; do cargo build --release --locked --target "$target" $features; done
app="target/mac/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create $(for target in $targets; do echo "target/$target/release/NbaWidget"; done) -output "$app/Contents/MacOS/$id"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/VERSION/$version/; s/NbaWidget/$id/; s/NBA Widget/$name/; s/github.nbawidget/github.$(echo $id | tr A-Z a-z)/" mac/Info.plist > "$app/Contents/Info.plist"
cp mac/NbaWidget.icns "$app/Contents/Resources/$id.icns"
codesign --force --sign - "$app" # Macs with Apple chips only run signed programs; this signature names nobody
ditto -c -k --keepParent "$app" "target/mac/$id-mac.zip"
