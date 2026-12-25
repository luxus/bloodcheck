#!/usr/bin/env bash
# Build Linux x86_64 AppImage in dist/:
#   - vein-<version>-x86_64.AppImage (+ .sha256)
#
# Expects blood/target/vein, blood/target/vein-chrome-sync,
# VEIN_WGPU_PREFIX (default: ~/.local/wgpu-native), linuxdeploy, and
# linuxdeploy-plugin-appimage on PATH.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-0.7.0}"
wgpu="${VEIN_WGPU_PREFIX:-$HOME/.local/wgpu-native}"

if [[ ! -f "$root/blood/target/vein" ]]; then
  echo "error: blood/target/vein not found" >&2
  exit 1
fi
if [[ ! -f "$wgpu/lib/libwgpu_native.so" ]]; then
  echo "error: $wgpu/lib/libwgpu_native.so not found" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

mkdir -p "$root/dist"
appdir="$work/AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/lib" \
  "$appdir/usr/share/vein/data" \
  "$appdir/usr/share/vein/data/locales" \
  "$appdir/usr/share/vein/fonts" \
  "$appdir/usr/share/vein/extensions/chrome-sync"

install -Dm755 "$root/blood/target/vein" "$appdir/usr/bin/vein"
if [[ -f "$root/blood/target/vein-chrome-sync" ]]; then
  install -Dm755 "$root/blood/target/vein-chrome-sync" "$appdir/usr/bin/vein-chrome-sync"
fi
install -Dm755 "$wgpu/lib/libwgpu_native.so" "$appdir/usr/lib/libwgpu_native.so"
install -m644 "$root/blood/vein_app/data/"*.json "$root/blood/vein_app/data/"*.ndjson "$root/blood/vein_app/data/"*.png \
  "$appdir/usr/share/vein/data/"
install -m644 "$root/blood/vein_app/data/locales/"*.json \
  "$appdir/usr/share/vein/data/locales/"
install -m644 "$root/blood/vein_app/assets/fonts/"*.ttf \
  "$root/blood/vein_app/assets/fonts/LICENSE.txt" \
  "$appdir/usr/share/vein/fonts/"
cp -r "$root/extensions/chrome-sync/." "$appdir/usr/share/vein/extensions/chrome-sync/"

if command -v patchelf >/dev/null 2>&1; then
  patchelf --set-rpath '$ORIGIN/../lib' "$appdir/usr/bin/vein"
fi

cd "$work"
linuxdeploy_args=(
  --appdir "$appdir"
  --library "$wgpu/lib/libwgpu_native.so"
  --desktop-file "$root/packaging/vein.desktop"
  --icon-file "$root/packaging/vein.png"
  --output appimage
)
libxkb="$(ldconfig -p | awk '/libxkbcommon\.so\.0 / && /x86-64/ {print $NF; exit}')"
if [[ -n "$libxkb" && -f "$libxkb" ]]; then
  linuxdeploy_args+=(--library "$libxkb")
fi

ARCH=x86_64 LINUXDEPLOY_OUTPUT_VERSION="$version" linuxdeploy "${linuxdeploy_args[@]}"

out="$root/dist/vein-${version}-x86_64.AppImage"
mv ./*.AppImage "$out"
(cd "$root/dist" && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
echo "built $out ($(stat -c%s "$out") bytes)"
