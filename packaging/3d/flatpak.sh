#!/usr/bin/env bash
# $DIST/cadcraft-3d-<version>-linux-x86_64.flatpak, from linux.sh's tarball. Needs flatpak and flatpak-builder.
set -euo pipefail
. "$(dirname "${BASH_SOURCE[0]}")/../env.sh"
ID=io.github.freemans32.cadcraft3d
NAME="cadcraft-3d-$VERSION-linux-x86_64"
HUB=https://dl.flathub.org/repo/flathub.flatpakrepo
WORK="$CARGO_TARGET_DIR/flatpak-3d"
rm -rf "$WORK"
mkdir -p "$WORK/stage"
tar -xzf "$DIST/$NAME.tar.gz" -C "$WORK/stage" --strip-components=1
cp "$ROOT/packaging/3d/flatpak.yml" "$WORK/$ID.yml"
flatpak remote-add --user --if-not-exists flathub "$HUB"
flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean --default-branch=stable \
  --repo="$WORK/repo" --state-dir="$WORK/state" "$WORK/build" "$WORK/$ID.yml"
flatpak build-bundle --runtime-repo="$HUB" "$WORK/repo" "$DIST/$NAME.flatpak" "$ID" stable
if [[ "${1:-}" = --test ]]; then
  flatpak install --user -y --noninteractive "$DIST/$NAME.flatpak"
  flatpak run --command=cadcraft-3d-cli "$ID" --version
fi
