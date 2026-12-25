#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_WASM="$SCRIPT_DIR/../public/vein-web.wasm"

mkdir -p "$(dirname "$OUT_WASM")"

UNWRAPPED_CLANG="$(ls -d /nix/store/*-clang-21.*/bin/clang 2>/dev/null | grep -v wrapper | head -n 1 || true)"
if [[ -z "$UNWRAPPED_CLANG" ]]; then
    echo "error: unwrapped clang-21 not found in /nix/store" >&2
    exit 1
fi

echo "==> checking vein_web"
(cd "$SCRIPT_DIR" && blood check .)

echo "==> testing vein_web"
(cd "$SCRIPT_DIR" && blood test .)

echo "==> building vein-web.wasm with BLOOD_CC=$UNWRAPPED_CLANG"
nix develop "path:$REPO_ROOT" -c env BLOOD_CC="$UNWRAPPED_CLANG" bash -c "
    set -euo pipefail
    cd '$SCRIPT_DIR'
    blood build . --emit cdylib --target wasm32-unknown-unknown -o '$OUT_WASM'
"

ls -lh "$OUT_WASM"
