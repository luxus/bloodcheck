#!/usr/bin/env bash
# Verify required toolchain and native build deps on self-hosted NixOS runners (e.g. lea).
set -euo pipefail

for cmd in rustc cargo python3 pkg-config; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "::error::$cmd is not installed on the self-hosted runner."
    exit 1
  fi
done

echo "rustc: $(rustc --version)"
echo "cargo: $(cargo --version)"
echo "python3: $(python3 --version)"

if command -v mold >/dev/null 2>&1; then
  echo "RUSTFLAGS=-C link-arg=-fuse-ld=mold" >> "${GITHUB_ENV}"
fi
