#!/bin/sh
# Blood links through `@response-file` arguments. Wrapped compilers such as Nix's
# clang inspect argv to decide whether to add link-only flags; a bare `@file`
# looks like a compile step, so `crt*.o` and `-L` paths are dropped and linking
# fails. Expand the response files first, then delegate to the host compiler.
#
# Set `BLOOD_HOST_CC` to the real compiler (default: `clang`); the justfile sets
# it from `BLOOD_CC` before pointing `BLOOD_CC` at this script.
set -eu
cc="${BLOOD_HOST_CC:-clang}"
# Nix dev shells carry the host libc/dev include flags in NIX_CFLAGS_COMPILE;
# Blood runs the compiler with a sanitized environment, so replay them here.
set -- ${NIX_CFLAGS_COMPILE:-} $(for arg in "$@"; do
    case "$arg" in
        @*) cat "${arg#@}" ;;
        *) printf '%s\n' "$arg" ;;
    esac
done)
exec "$cc" "$@"
