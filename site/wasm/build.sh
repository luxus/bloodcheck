#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_WASM="$SCRIPT_DIR/../public/vein-web.wasm"

mkdir -p "$(dirname "$OUT_WASM")" "$SCRIPT_DIR/../public/data"
cp "$REPO_ROOT/blood/vein_app/data/trade2_stats.json" "$SCRIPT_DIR/../public/data/"
cp "$REPO_ROOT/blood/vein_app/data/stat_aliases.json" "$SCRIPT_DIR/../public/data/"
cp "$REPO_ROOT/blood/vein_app/data/lower_better_stats.json" "$SCRIPT_DIR/../public/data/"

UNWRAPPED_CLANG="$(ls -d /nix/store/*-clang-21.*/bin/clang 2>/dev/null | grep -v wrapper | head -n 1 || true)"
if [[ -z "$UNWRAPPED_CLANG" ]]; then
    echo "error: unwrapped clang-21 not found in /nix/store" >&2
    exit 1
fi

echo "==> checking and testing vein_web inside nix develop (blood 0.0.23)"
nix develop "path:$REPO_ROOT" -c env BLOOD_HOST_CC=clang BLOOD_CC="$REPO_ROOT/blood/cc.sh" bash -c '
    set -euo pipefail
    cd "$1"
    blood check .
    blood test .
' _ "$SCRIPT_DIR"

echo "==> building vein-web.wasm with BLOOD_CC=$UNWRAPPED_CLANG"
nix develop "path:$REPO_ROOT" -c env BLOOD_CC="$UNWRAPPED_CLANG" bash -c '
    set -euo pipefail
    cd "$1"
    blood build . --emit cdylib --target wasm32-unknown-unknown -o "$2"
' _ "$SCRIPT_DIR" "$OUT_WASM"

OUT_UI_WASM="$SCRIPT_DIR/../public/vein-ui.wasm"
echo "==> building vein-ui.wasm (1:1 pkg/ui/web overlay) with BLOOD_CC=$UNWRAPPED_CLANG"
nix develop "path:$REPO_ROOT" -c env BLOOD_CC="$UNWRAPPED_CLANG" bash -c '
    set -euo pipefail
    cd "$1"
    blood build vein_web_ui --emit cdylib --target wasm32-unknown-unknown -o "$2"
' _ "$REPO_ROOT/blood" "$OUT_UI_WASM"

if command -v node >/dev/null 2>&1; then
    node -e '
        const fs = require("fs");
        for (const p of process.argv.slice(1)) {
            const m = new WebAssembly.Module(fs.readFileSync(p));
            const imps = WebAssembly.Module.imports(m);
            if (imps.length !== 0) {
                console.error("ERROR: unexpected WASM imports in", p, imps);
                process.exit(1);
            }
            console.log("OK zero-import:", p);
        }
    ' "$OUT_WASM" "$OUT_UI_WASM"
fi

ls -lh "$OUT_WASM" "$OUT_UI_WASM"
