#!/usr/bin/env bash
# CADCraft 3D for Linux x86_64, in $DIST: .tar.gz, .deb, .rpm, .pkg.tar.zst and .AppImage.
# Needs cargo, nfpm and appimagetool in PATH. --skip-build packages the binaries already built.
# Build on an old distribution (CI: Ubuntu 22.04, glibc 2.35), so that the result runs on newer ones.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
HERE="$ROOT/packaging/3d"
ID=io.github.freemans32.cadcraft3d
NAME="cadcraft-3d-$VERSION-linux-x86_64"
if [[ "${1:-}" != --skip-build ]]; then
  (cd "$ROOT" && cargo build --release --locked -p cadcraft -p cadcraft-cli --features cadcraft/3d,cadcraft-cli/3d)
fi
WORK="$CARGO_TARGET_DIR/linux-3d"
rm -rf "$WORK"
T="$WORK/tree"
# The two programs keep their names side by side in their own folder (one looks for the other
# there); the links in bin/ do not meet the official package's.
install -Dm755 -t "$T/lib/cadcraft-3d" "$CARGO_TARGET_DIR/release/cadcraft" "$CARGO_TARGET_DIR/release/cadcraft-cli"
strip "$T"/lib/cadcraft-3d/*
mkdir -p "$T/bin"
ln -s ../lib/cadcraft-3d/cadcraft "$T/bin/cadcraft-3d"
ln -s ../lib/cadcraft-3d/cadcraft-cli "$T/bin/cadcraft-3d-cli"
install -Dm644 "$HERE/cadcraft-3d.desktop" "$T/share/applications/$ID.desktop"
# The detached tool windows have an app id of their own: a hidden entry gives them the icon.
sed -e "s|^StartupWMClass=.*|&.dialog\nNoDisplay=true|" -e '/^MimeType=/d' "$HERE/cadcraft-3d.desktop" >"$T/share/applications/$ID.dialog.desktop"
install -Dm644 "$ROOT/packaging/linux/ai.storyteller.cadcraft.mime.xml" "$T/share/mime/packages/$ID.xml"
mkdir -p "$T/share/metainfo" "$T/share/doc/cadcraft-3d"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$CADCRAFT_BUILD_DATE/" "$HERE/metainfo.xml.in" >"$T/share/metainfo/$ID.metainfo.xml"
for s in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$ROOT/assets/app-icon-3d/hicolor/$s.png" "$T/share/icons/hicolor/${s}x$s/apps/$ID.png"
done
cp "$ROOT"/{LICENSE-MIT,LICENSE-APACHE,NOTICE,ATTRIBUTION.md} "$T/share/doc/cadcraft-3d/"
cp "$ROOT/licenses/solidcore/NOTICE" "$T/share/doc/cadcraft-3d/NOTICE-solidcore"
copy_font_licences "$T/share/doc/cadcraft-3d"
"$T/bin/cadcraft-3d-cli" --version

cp -a "$T" "$WORK/$NAME"
tar -C "$WORK" -czf "$DIST/$NAME.tar.gz" "$NAME"
cp "$HERE/nfpm.yaml" "$ROOT/packaging/linux/postinst.sh" "$WORK/"
for f in deb rpm archlinux; do
  ext=$f
  [[ $f = archlinux ]] && ext=pkg.tar.zst
  (cd "$WORK" && nfpm package -f nfpm.yaml -p "$f" -t "$DIST/$NAME.$ext")
done

A="$WORK/AppDir"
mkdir -p "$A"
cp -a "$T" "$A/usr"
ln -s usr/bin/cadcraft-3d "$A/AppRun"
cp "$HERE/cadcraft-3d.desktop" "$A/$ID.desktop"
cp "$ROOT/assets/app-icon-3d/hicolor/256.png" "$A/$ID.png"
ln -s "$ID.png" "$A/.DirIcon"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 appimagetool --no-appstream "$A" "$DIST/$NAME.AppImage"
ls -lh "$DIST"
