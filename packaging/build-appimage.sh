#!/usr/bin/env bash
# Build Linux x86_64 release artifacts in dist/:
#   - bargain_poe2-<version>-x86_64.AppImage (+ .sha256)
#   - bargain_poe2-<version>-x86_64-unknown-linux-gnu.tar.gz (+ .sha256)
#
# Needs: cargo, linuxdeploy, linuxdeploy-plugin-appimage (CI downloads them;
# see .github/workflows/release.yml). Build on an older distro (CI uses
# Ubuntu 22.04) so the AppImage runs on newer ones with a newer glibc.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="${1:-$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)}"
if [[ -z "$version" ]]; then
  echo "error: could not determine version" >&2
  exit 1
fi

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

if [[ ! -f "$root/blood/target/libbargain_core.a" ]]; then
  mkdir -p "$root/blood/target"
  (cd "$root/blood" && blood build bargain_core --emit staticlib --emit-header target/bargain_core.h -o target/libbargain_core.a)
fi

cargo build --release --locked -p bargain-overlay --manifest-path "$root/Cargo.toml"

mkdir -p "$root/dist"

# 1. Portable tar.gz (binary + Chrome sync extension + docs)
tar_dir="$work/bargain_poe2-${version}-x86_64-unknown-linux-gnu"
mkdir -p "$tar_dir/extensions"
cp "$root/target/release/bargain_poe2" "$tar_dir/bargain_poe2"
cp -r "$root/extensions/chrome-sync" "$tar_dir/extensions/chrome-sync"
cp "$root/packaging/bargain_poe2.desktop" "$root/packaging/bargain_poe2.png" "$tar_dir/"
cp "$root/README.md" "$root/CHANGELOG.md" "$tar_dir/"
tar_out="$root/dist/bargain_poe2-${version}-x86_64-unknown-linux-gnu.tar.gz"
tar -C "$work" -czf "$tar_out" "$(basename "$tar_dir")"
(cd "$root/dist" && sha256sum "$(basename "$tar_out")" > "$(basename "$tar_out").sha256")
echo "built $tar_out ($(stat -c%s "$tar_out") bytes)"

# 2. AppImage (bundles libxkbcommon for winit dlopen)
cd "$work"
libpath="$(ldconfig -p | awk '/libxkbcommon\.so\.0 / && /x86-64/ {print $NF; exit}')"
if [[ -z "$libpath" ]]; then
  echo "error: libxkbcommon.so.0 (x86-64) not found via ldconfig" >&2
  exit 1
fi
libdir="$(dirname "$libpath")"

linuxdeploy_args=(
  --appdir AppDir
  --executable "$root/target/release/bargain_poe2"
  --library "$libdir/libxkbcommon.so.0"
  --desktop-file "$root/packaging/bargain_poe2.desktop"
  --icon-file "$root/packaging/bargain_poe2.png"
  --output appimage
)
if [[ -f "$libdir/libxkbcommon-x11.so.0" ]]; then
  linuxdeploy_args+=(--library "$libdir/libxkbcommon-x11.so.0")
fi

ARCH=x86_64 LINUXDEPLOY_OUTPUT_VERSION="$version" linuxdeploy "${linuxdeploy_args[@]}"

out="$root/dist/bargain_poe2-${version}-x86_64.AppImage"
mv ./*.AppImage "$out"
size_bytes="$(stat -c%s "$out")"
max_bytes=$((40 * 1024 * 1024))
if (( size_bytes > max_bytes )); then
  echo "error: AppImage size ${size_bytes} bytes exceeds 40 MiB gate (${max_bytes})" >&2
  exit 1
fi
(cd "$root/dist" && sha256sum "$(basename "$out")" > "$(basename "$out").sha256")
echo "built $out (${size_bytes} bytes)"
