#!/usr/bin/env bash
# $DIST/cadcraft-3d-<version>-macos-<arch>.dmg for the Mac it runs on, or the target named: macos.sh [aarch64|x86_64].
# Signed ad hoc only (no Apple certificate), so macOS asks before the first start.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
ARCH="${1:-$(uname -m | sed s/arm64/aarch64/)}"
TARGET="$ARCH-apple-darwin"
export MACOSX_DEPLOYMENT_TARGET=11.0
(cd "$ROOT" && cargo build --release --locked --target "$TARGET" -p cadcraft -p cadcraft-cli --features cadcraft/3d,cadcraft-cli/3d)
WORK="$CARGO_TARGET_DIR/macos-3d"
APP="$WORK/dmg/CADCraft 3D.app"
rm -rf "$WORK"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$WORK/icon.iconset"
cp "$CARGO_TARGET_DIR/$TARGET/release/cadcraft" "$APP/Contents/MacOS/CADCraft 3D"
cp "$CARGO_TARGET_DIR/$TARGET/release/cadcraft-cli" "$APP/Contents/MacOS/cadcraft-cli"
for s in 16 32 128 256 512; do cp "$ROOT/assets/app-icon-3d/hicolor/$s.png" "$WORK/icon.iconset/icon_${s}x$s.png"; done
for s in 16 32 128 256; do cp "$ROOT/assets/app-icon-3d/hicolor/$((s * 2)).png" "$WORK/icon.iconset/icon_${s}x$s@2x.png"; done
iconutil -c icns "$WORK/icon.iconset" -o "$APP/Contents/Resources/CADCraft 3D.icns"
# Upstream's property list (languages, file types), with the fork's id and name.
sed -e "s/@VERSION@/$VERSION/g" -e "s/@SHORT_VERSION@/${VERSION%%-*}/g" -e "s/@BUILD_SHA@/$CADCRAFT_BUILD_SHA/g" \
  -e 's/ai\.storyteller\.cadcraft/io.github.freemans32.cadcraft3d/g' -e 's|<string>CADCraft</string>|<string>CADCraft 3D</string>|' \
  "$ROOT/packaging/macos/Info.plist.in" >"$APP/Contents/Info.plist"
plutil -lint "$APP/Contents/Info.plist"
cp "$ROOT"/{LICENSE-MIT,LICENSE-APACHE,NOTICE,ATTRIBUTION.md} "$APP/Contents/Resources/"
cp "$ROOT/licenses/solidcore/NOTICE" "$APP/Contents/Resources/NOTICE-solidcore"
copy_font_licences "$APP/Contents/Resources"
codesign --force --sign - "$APP/Contents/MacOS/cadcraft-cli"
codesign --force --sign - "$APP"
codesign --verify --strict --deep "$APP"
ln -s /Applications "$WORK/dmg/Applications"
# makehybrid attaches no device, unlike `create -srcfolder`, which fails now and then on CI ("Resource busy").
hdiutil makehybrid -hfs -hfs-volume-name "CADCraft 3D" -o "$WORK/raw.dmg" "$WORK/dmg"
hdiutil convert "$WORK/raw.dmg" -format UDZO -o "$DIST/cadcraft-3d-$VERSION-macos-$ARCH.dmg"
ls -lh "$DIST"
