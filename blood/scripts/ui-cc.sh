#!/bin/sh
# Compiler wrapper for the Blood `pkg/ui` native host.
#
# Blood clears CPATH/C_INCLUDE_PATH and runs the compiler with a sanitized
# environment. Replay the host dev-shell flags, expand `@response-file`
# invocations, and locate wgpu-native v29 + XCB (not always in pkg-config).
set -eu
cc="${BLOOD_HOST_CC:-clang}"
wgpu="${VEIN_WGPU_PREFIX:-$HOME/.local/wgpu-native}"

flags="${NIX_CFLAGS_COMPILE:-}"
libs=""

if [ -z "${NIX_BUILD_TOP:-}" ]; then
for dir in /nix/store/*-libxcb-*-dev/include; do
    [ -f "$dir/xcb/xcb.h" ] && flags="$flags -isystem $dir" && break
done
for dir in /nix/store/*-harfbuzz-*-dev/include/harfbuzz; do
    [ -f "$dir/hb.h" ] && flags="$flags -isystem $dir" && break
done
for dir in /nix/store/*-harfbuzz-*/lib; do
    if [ -f "$dir/libharfbuzz.so" ] && file -L "$dir/libharfbuzz.so" | grep -q "64-bit"; then
        libs="$libs -L$dir -Wl,-rpath,$dir"
        break
    fi
done
for dir in /nix/store/*-libxcb-1.*/lib; do
    if [ -f "$dir/libxcb.so" ] && [ -f "$dir/libxcb-randr.so" ] \
        && file -L "$dir/libxcb.so" | grep -q "64-bit"; then
        libs="$libs -L$dir"
        break
    fi
done
for dir in /nix/store/*-mesa-*/lib; do
    if [ -f "$dir/libvulkan_lvp.so" ] || ls "$dir"/libvulkan.so.1 >/dev/null 2>&1; then
        libs="$libs -L$dir"
        break
    fi
done
for dir in /nix/store/*-vulkan-loader-*/lib; do
    if [ -f "$dir/libvulkan.so.1" ] && file -L "$dir/libvulkan.so.1" | grep -q "64-bit"; then
        libs="$libs -L$dir -Wl,-rpath,$dir -Wl,--no-as-needed -l:libvulkan.so.1"
        break
    fi
done
fi

if [ -n "${VEIN_WGPU_INCLUDE:-}" ] && [ -f "$VEIN_WGPU_INCLUDE/webgpu/webgpu.h" ]; then
    flags="$flags -DUI_LINUX_HAS_WGPU=1 -isystem $VEIN_WGPU_INCLUDE"
    if [ -n "${VEIN_WGPU_LIB:-}" ] && [ -d "$VEIN_WGPU_LIB" ]; then
        libs="$libs -L$VEIN_WGPU_LIB -Wl,-rpath,$VEIN_WGPU_LIB"
    fi
elif [ -f "$wgpu/include/webgpu/webgpu.h" ]; then
    flags="$flags -DUI_LINUX_HAS_WGPU=1 -isystem $wgpu/include"
    libs="$libs -L$wgpu/lib -Wl,-rpath,$wgpu/lib"
fi
if command -v pkg-config >/dev/null 2>&1; then
    for pkg in wayland-client xkbcommon fontconfig freetype2 harfbuzz xcb xcb-randr; do
        add=$(pkg-config --cflags --libs "$pkg" 2>/dev/null) && flags="$flags $add"
    done
fi

# shellcheck disable=SC2046
set -- $flags $libs $(for arg in "$@"; do
    case "$arg" in
        @*) cat "${arg#@}" ;;
        *) printf '%s\n' "$arg" ;;
    esac
done)
exec "$cc" "$@"
