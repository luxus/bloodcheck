#!/usr/bin/env bash
# Compiler wrapper (`BLOOD_CC`) for Bloodshot on NixOS.
#
# Blood clears CPATH/C_INCLUDE_PATH and runs the compiler with a sanitized
# environment. Replay Nix dev-shell flags, pkg-config flags for Bloodshot's
# Linux FFI libs, wgpu-native v29 headers/libs, libvulkan.so.1, and expand
# `@response-file` invocations before exec'ing Clang.
set -euo pipefail

cc="${BLOOD_HOST_CC:-clang}"
flags=""
libs=""

# Replay Nix wrapper flags if present.
if [ -n "${NIX_CFLAGS_COMPILE:-}" ]; then
  flags="$flags $NIX_CFLAGS_COMPILE"
fi
if [ -n "${NIX_LDFLAGS:-}" ]; then
  libs="$libs $NIX_LDFLAGS"
fi

# Query pkg-config for Bloodshot's Linux native dependencies.
if command -v pkg-config >/dev/null 2>&1; then
  pc_pkgs=(
    glu fribidi libexif cairo
    libswscale libavformat libavcodec libavutil
    zlib libpng harfbuzz fontconfig freetype2
    wayland-client xkbcommon xcb xcb-randr
  )
  for pkg in "${pc_pkgs[@]}"; do
    if add="$(pkg-config --cflags "$pkg" 2>/dev/null)"; then
      flags="$flags $add"
    fi
    if add="$(pkg-config --libs "$pkg" 2>/dev/null)"; then
      libs="$libs $add"
    fi
  done
  # Add rpath for pkg-config libdirs so binaries find shared libraries cleanly.
  for dir in $(pkg-config --libs-only-L "${pc_pkgs[@]}" 2>/dev/null | tr ' ' '\n' | sed -n 's/^-L//p' | sort -u); do
    if [ -d "$dir" ]; then
      libs="$libs -Wl,-rpath,$dir"
    fi
  done
fi

# wgpu-native v29 headers and runtime library.
if [ -n "${VEIN_WGPU_INCLUDE:-}" ] && [ -f "$VEIN_WGPU_INCLUDE/webgpu/webgpu.h" ]; then
  flags="$flags -DUI_LINUX_HAS_WGPU=1 -isystem $VEIN_WGPU_INCLUDE"
  if [ -n "${VEIN_WGPU_LIB:-}" ] && [ -d "$VEIN_WGPU_LIB" ]; then
    libs="$libs -L$VEIN_WGPU_LIB -Wl,-rpath,$VEIN_WGPU_LIB"
  fi
fi

# Fallback Nix store scan if any header/lib wasn't covered by pkg-config.
if [ -z "${NIX_BUILD_TOP:-}" ]; then
  for dir in /nix/store/*-libxcb-*-dev/include; do
    [ -f "$dir/xcb/xcb.h" ] && flags="$flags -isystem $dir" && break
  done
  for dir in /nix/store/*-harfbuzz-*-dev/include/harfbuzz; do
    [ -f "$dir/hb.h" ] && flags="$flags -isystem $dir" && break
  done
  for dir in /nix/store/*-vulkan-loader-*/lib; do
    if [ -f "$dir/libvulkan.so.1" ] && file -L "$dir/libvulkan.so.1" | grep -q "64-bit"; then
      libs="$libs -L$dir -Wl,-rpath,$dir -Wl,--no-as-needed -l:libvulkan.so.1"
      break
    fi
  done
fi

# Expand `@response-file` arguments safely into an array.
extra_args=()
for arg in "$@"; do
  case "$arg" in
    @*)
      rf="${arg#@}"
      if [ -f "$rf" ]; then
        while IFS= read -r line || [ -n "$line" ]; do
          [ -n "$line" ] || continue
          # Strip optional surrounding quotes emitted by response writers.
          case "$line" in
            \"*\") line="${line#\"}"; line="${line%\"}" ;;
          esac
          extra_args+=("$line")
        done < "$rf"
      else
        extra_args+=("$arg")
      fi
      ;;
    *)
      extra_args+=("$arg")
      ;;
  esac
done

# Drop legacy FHS paths (/usr/include/*, /usr/local/*) when on NixOS.
filtered_args=()
for arg in "${extra_args[@]}"; do
  case "$arg" in
    -I/usr/include/*|-I/usr/local/include|-L/usr/local/lib|-Wl,-rpath,/usr/local/lib)
      continue
      ;;
    *)
      filtered_args+=("$arg")
      ;;
  esac
done

# Detect whether this invocation is linking or compile-only, and whether optimization is enabled.
is_compile_only=0
has_opt=0
for arg in "${filtered_args[@]}"; do
  case "$arg" in
    -c|-S|-E|-M|-MM) is_compile_only=1 ;;
    -O1|-O2|-O3|-Os|-Oz|-Og|-O) has_opt=1 ;;
  esac
done

# glibc warns on _FORTIFY_SOURCE without -O, which turns into an error under -Werror (e.g. `blood test`).
if [ "$has_opt" -eq 0 ] && [ -n "${NIX_HARDENING_ENABLE:-}" ]; then
  filtered_hardening=""
  for h in $NIX_HARDENING_ENABLE; do
    case "$h" in
      fortify|fortify3) continue ;;
      *) filtered_hardening="$filtered_hardening $h" ;;
    esac
  done
  export NIX_HARDENING_ENABLE="${filtered_hardening# }"
fi

# shellcheck disable=SC2206
flag_arr=($flags)
# shellcheck disable=SC2206
lib_arr=($libs)

if [ "$is_compile_only" -eq 1 ]; then
  exec "$cc" "${flag_arr[@]}" "${filtered_args[@]}"
else
  exec "$cc" "${flag_arr[@]}" "${filtered_args[@]}" "${lib_arr[@]}"
fi
