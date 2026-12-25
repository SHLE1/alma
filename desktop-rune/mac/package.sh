#!/usr/bin/env bash
# Builds dist/Alma Code.app and its zip, for the Mac this runs on: the Rune
# app with alma-core beside it. MAC_APP_SIGN is a codesign identity; without
# one the app is signed ad hoc, for this Mac or a download the user lets in.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
build=${BUILD_NUMBER:-$(git rev-list --count HEAD)}
app="dist/Alma Code.app"
export MACOSX_DEPLOYMENT_TARGET=13.0

cargo build --release --locked
rm -rf dist
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "${CARGO_TARGET_DIR:-target}/release/alma" "$app/Contents/MacOS/alma"
(cd ../server-go && CGO_ENABLED=${CGO_ENABLED:-1} go build -trimpath -ldflags="-s -w -X main.buildVersion=$version" \
	-o "../desktop-rune/$app/Contents/MacOS/alma-core" ./cmd/alma-core)
sed -e "s/VERSION/$version/" -e "s/BUILD/$build/" mac/Info.plist > "$app/Contents/Info.plist"

icons=$(mktemp -d)/icon.iconset
mkdir "$icons"
for s in 16 32 128 256; do
	sips -z $s $s ../build/icon.png --out "$icons/icon_${s}x$s.png" >/dev/null
	sips -z $((s * 2)) $((s * 2)) ../build/icon.png --out "$icons/icon_${s}x$s@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

sign=${MAC_APP_SIGN:--}
codesign --force --sign "$sign" "$app/Contents/MacOS/alma-core"
codesign --force --sign "$sign" "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "dist/Alma-Code-$version-$(uname -m).zip"
du -sh "$app" dist/*.zip
