#!/usr/bin/env bash
# Build Linux x86_64 AppImage in dist/:
#   - bloodcheck-<version>-x86_64.AppImage (+ .sha256)
#
# Expects blood/target/bloodcheck, blood/target/bloodcheck-chrome-sync,
# BLOODCHECK_WGPU_PREFIX (default: ~/.local/wgpu-native), linuxdeploy, and
# linuxdeploy-plugin-appimage on PATH.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-0.3.0}"
wgpu="${BLOODCHECK_WGPU_PREFIX:-$HOME/.local/wgpu-native}"

if [[ ! -f "$root/blood/target/bloodcheck" ]]; then
  echo "error: blood/target/bloodcheck not found" >&2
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
  "$appdir/usr/share/bloodcheck/data" \
  "$appdir/usr/share/bloodcheck/fonts" \
  "$appdir/usr/share/bloodcheck/extensions/chrome-sync"

install -Dm755 "$root/blood/target/bloodcheck" "$appdir/usr/bin/bloodcheck"
if [[ -f "$root/blood/target/bloodcheck-chrome-sync" ]]; then
  install -Dm755 "$root/blood/target/bloodcheck-chrome-sync" "$appdir/usr/bin/bloodcheck-chrome-sync"
fi
install -Dm755 "$wgpu/lib/libwgpu_native.so" "$appdir/usr/lib/libwgpu_native.so"
install -m644 "$root/blood/bloodcheck_app/data/"*.json "$root/blood/bloodcheck_app/data/"*.ndjson \
  "$appdir/usr/share/bloodcheck/data/"
install -m644 "$root/blood/bloodcheck_app/assets/fonts/"*.ttf \
  "$root/blood/bloodcheck_app/assets/fonts/LICENSE.txt" \
  "$appdir/usr/share/bloodcheck/fonts/"
cp -r "$root/extensions/chrome-sync/." "$appdir/usr/share/bloodcheck/extensions/chrome-sync/"

if command -v patchelf >/dev/null 2>&1; then
  patchelf --set-rpath '$ORIGIN/../lib' "$appdir/usr/bin/bloodcheck"
fi

cd "$work"
linuxdeploy_args=(
  --appdir "$appdir"
  --library "$wgpu/lib/libwgpu_native.so"
  --desktop-file "$root/packaging/bloodcheck.desktop"
  --icon-file "$root/packaging/bloodcheck.png"
  --output appimage
)
libxkb="$(ldconfig -p | awk '/libxkbcommon\.so\.0 / && /x86-64/ {print $NF; exit}')"
if [[ -n "$libxkb" && -f "$libxkb" ]]; then
  linuxdeploy_args+=(--library "$libxkb")
fi

ARCH=x86_64 LINUXDEPLOY_OUTPUT_VERSION="$version" linuxdeploy "${linuxdeploy_args[@]}"

out="$root/dist/bloodcheck-${version}-x86_64.AppImage"
mv ./*.AppImage "$out"
(cd "$root/dist" && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
echo "built $out ($(stat -c%s "$out") bytes)"
