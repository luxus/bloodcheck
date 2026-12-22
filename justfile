set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

# Run all local CI checks
ci: scripts fmt clippy test

# Run Blood workspace checks, tests (including pkg/verify proofs), dependency budget, and repo guards
scripts: blood-check blood-test blood-guards

# Sync stat aliases using Blood bargain-tool
sync-stats *args:
    mkdir -p blood/target
    cd blood && blood build bargain_tool.main -o target/bargain-tool
    ./blood/target/bargain-tool sync-stats {{args}}

# Type-check and lint the Blood workspace
blood-check:
    cd blood && blood check && blood lint bargain_tool bargain_core bargain_chrome_sync promo_video

# Run all Blood workspace tests (including pkg/verify model proofs)
blood-test:
    cd blood && blood test

# Build and run Blood bargain-tool guards and dependency budget checks
blood-guards:
    mkdir -p blood/target
    cd blood && blood build bargain_tool.main -o target/bargain-tool
    ./blood/target/bargain-tool guards .
    ./blood/target/bargain-tool dep-budget --repo .

# Build Blood bargain_core staticlib and verify Rust --features blood-engine FFI
blood-ffi-test:
    mkdir -p blood/target
    cd blood && blood build bargain_core --emit staticlib --emit-header target/bargain_core.h -o target/libbargain_core.a
    cargo clippy --locked -p bargain-parser -p bargain-trade -p bargain-overlay --features blood-engine --all-targets -- -D warnings
    cargo test --locked -p bargain-parser -p bargain-trade --features blood-engine
    cargo build --locked -p bargain-overlay --features blood-engine

# Build the standalone Blood Chrome Native Messaging host
blood-chrome-sync:
    mkdir -p blood/target
    cd blood && blood build bargain_chrome_sync.main -o target/bargain-chrome-sync

# Render the 10-second 1080p60 promo showcase video via Blood + ffmpeg
promo-video:
    mkdir -p blood/target dist
    cd blood && blood build promo_video.main -o target/promo-video
    ./blood/target/promo-video --out-wav dist/bargain_poe2_demo.wav --screenshots docs/screenshots --raw-rgba \
        | ffmpeg -y -loglevel warning -f rawvideo -pix_fmt rgba -s 1920x1080 -r 60 -i - -i dist/bargain_poe2_demo.wav \
            -c:v libx264 -pix_fmt yuv420p -crf 18 -preset medium -movflags +faststart \
            -c:a aac -b:a 192k -shortest dist/bargain_poe2_demo.mp4

# Run all Blood checks, tests, guards, FFI verification, and native host build
blood-ci: blood-check blood-test blood-guards blood-ffi-test blood-chrome-sync

# Check formatting
fmt:
    cargo fmt --all --check

# Apply formatting
fmt-fix:
    cargo fmt --all

# Lint with Clippy (defaults to --workspace; pass e.g. `-p bargain-parser` to scope)
clippy *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
        cargo clippy --locked --workspace --all-targets -- -D warnings
    else
        cargo clippy --locked "$@" --all-targets -- -D warnings
    fi

# Run tests (uses cargo-nextest when installed; defaults to --workspace)
test *args:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$#" -eq 0 ]; then
        if command -v cargo-nextest >/dev/null 2>&1; then
            cargo nextest run --locked --workspace --no-tests=pass
            cargo test --locked --workspace --doc
        else
            cargo test --locked --workspace
        fi
    else
        if command -v cargo-nextest >/dev/null 2>&1; then
            cargo nextest run --locked --no-tests=pass "$@"
        else
            cargo test --locked "$@"
        fi
    fi

# Run the overlay binary
run *args:
    cargo run --locked -p bargain-overlay -- {{args}}
