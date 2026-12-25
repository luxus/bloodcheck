#!/usr/bin/env bash
# Build Linux x86_64 single-file Flatpak bundle in dist/:
#   - vein-<version>-x86_64.flatpak (+ .sha256)
#
# Uses only the standard `flatpak` CLI (no heavy SDK download needed).
# Expects blood/target/vein and libwgpu_native.so via VEIN_WGPU_LIB or
# VEIN_WGPU_PREFIX (default: ~/.local/wgpu-native).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-0.7.1}"
app_id="ai.luxus.vein"
runtime="org.freedesktop.Platform/x86_64/24.08"

if [[ ! -f "$root/blood/target/vein" ]]; then
  echo "error: blood/target/vein not found" >&2
  exit 1
fi

wgpu_lib=""
if [[ -n "${VEIN_WGPU_LIB:-}" && -f "${VEIN_WGPU_LIB}/libwgpu_native.so" ]]; then
  wgpu_lib="${VEIN_WGPU_LIB}/libwgpu_native.so"
elif [[ -f "${VEIN_WGPU_PREFIX:-$HOME/.local/wgpu-native}/lib/libwgpu_native.so" ]]; then
  wgpu_lib="${VEIN_WGPU_PREFIX:-$HOME/.local/wgpu-native}/lib/libwgpu_native.so"
else
  echo "error: libwgpu_native.so not found (set VEIN_WGPU_LIB or VEIN_WGPU_PREFIX)" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

build_dir="$work/build"
repo_dir="$work/repo"
mkdir -p "$root/dist" "$repo_dir"

mkdir -p "$build_dir/files" "$build_dir/var"
cat > "$build_dir/metadata" <<EOF
[Application]
name=${app_id}
runtime=${runtime}
sdk=org.freedesktop.Sdk/x86_64/24.08
EOF

app="$build_dir/files"
mkdir -p \
  "$app/bin" \
  "$app/lib" \
  "$app/share/vein/data/locales" \
  "$app/share/vein/fonts" \
  "$app/share/vein/extensions/chrome-sync" \
  "$app/share/applications" \
  "$app/share/metainfo" \
  "$app/share/icons/hicolor/256x256/apps" \
  "$app/share/icons/hicolor/128x128/apps" \
  "$app/share/icons/hicolor/48x48/apps" \
  "$app/share/icons/hicolor/16x16/apps"

install -Dm755 "$root/blood/target/vein" "$app/bin/vein"
if [[ -f "$root/blood/target/vein-chrome-sync" ]]; then
  install -Dm755 "$root/blood/target/vein-chrome-sync" "$app/bin/vein-chrome-sync"
fi
install -Dm755 "$wgpu_lib" "$app/lib/libwgpu_native.so"
if command -v patchelf >/dev/null 2>&1; then
  patchelf --set-rpath '$ORIGIN/../lib' "$app/bin/vein"
fi

install -m644 "$root/blood/vein_app/data/"*.json "$root/blood/vein_app/data/"*.ndjson "$root/blood/vein_app/data/"*.png \
  "$app/share/vein/data/"
install -m644 "$root/blood/vein_app/data/locales/"*.json \
  "$app/share/vein/data/locales/"
install -m644 "$root/blood/vein_app/assets/fonts/"*.ttf "$root/blood/vein_app/assets/fonts/LICENSE.txt" \
  "$app/share/vein/fonts/"
cp -r "$root/extensions/chrome-sync/." "$app/share/vein/extensions/chrome-sync/"

install -Dm644 "$root/packaging/${app_id}.desktop" "$app/share/applications/${app_id}.desktop"
install -Dm644 "$root/packaging/${app_id}.metainfo.xml" "$app/share/metainfo/${app_id}.metainfo.xml"
install -Dm644 "$root/packaging/vein.png" "$app/share/icons/hicolor/256x256/apps/${app_id}.png"
install -Dm644 "$root/extensions/chrome-sync/icons/icon128.png" "$app/share/icons/hicolor/128x128/apps/${app_id}.png"
install -Dm644 "$root/extensions/chrome-sync/icons/icon48.png" "$app/share/icons/hicolor/48x48/apps/${app_id}.png"
install -Dm644 "$root/extensions/chrome-sync/icons/icon16.png" "$app/share/icons/hicolor/16x16/apps/${app_id}.png"

flatpak build-finish "$build_dir" \
  --command=vein \
  --share=ipc \
  --share=network \
  --socket=wayland \
  --socket=fallback-x11 \
  --device=dri \
  --talk-name=org.kde.StatusNotifierWatcher \
  --talk-name=org.freedesktop.Notifications \
  --filesystem=xdg-run/hypr:ro \
  --filesystem=~/.local/share/Steam:ro \
  --filesystem=~/.var/app/com.valvesoftware.Steam:ro \
  --env=VEIN_DATA=/app/share/vein/data

flatpak build-export --disable-sandbox "$repo_dir" "$build_dir"
out="$root/dist/vein-${version}-x86_64.flatpak"
flatpak build-bundle \
  --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo \
  "$repo_dir" "$out" "$app_id"
(cd "$root/dist" && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
echo "built $out ($(stat -c%s "$out") bytes) [runtime: $runtime]"
