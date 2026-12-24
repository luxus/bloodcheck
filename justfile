set shell := ["bash", "-euo", "pipefail", "-c"]
set positional-arguments := true

# Run every static check and test.
ci: scripts

# Blood checks, tests (including pkg/verify proofs), guards, and the app build.
scripts: blood-check blood-test blood-guards

# Type-check and lint the Blood workspace.
blood-check:
    cd blood && blood check && blood lint bloodcheck_tool bloodcheck_core bloodcheck_trade bloodcheck_platform bloodcheck_overlay bloodcheck_app bloodcheck_chrome_sync promo_video

# Run all Blood workspace tests (including pkg/verify model proofs).
blood-test:
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/cc.sh" blood test

# Build and run the Blood repository guardrails and dependency budget.
blood-guards:
    mkdir -p blood/target
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/cc.sh" blood build bloodcheck_tool.main -o target/bloodcheck-tool
    ./blood/target/bloodcheck-tool guards .

# Build the native Blood overlay (`pkg/ui`). Needs Clang 19+, wgpu-native v29, and
# the Wayland/XCB/xkbcommon/FreeType/Fontconfig development packages.
blood-app:
    mkdir -p blood/target
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/scripts/ui-cc.sh" blood build bloodcheck_app.main -o target/bloodcheck

# Build and run the overlay.
run: blood-app
    ./blood/target/bloodcheck

# Sync stat aliases using the Blood tool.
sync-stats *args:
    mkdir -p blood/target
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/cc.sh" blood build bloodcheck_tool.main -o target/bloodcheck-tool
    ./blood/target/bloodcheck-tool sync-stats {{args}}

# Build the standalone Blood Chrome Native Messaging host.
blood-chrome-sync:
    mkdir -p blood/target
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/cc.sh" blood build bloodcheck_chrome_sync.main -o target/bloodcheck-chrome-sync

# Render the 10-second 1080p60 promo showcase via Blood + ffmpeg.
promo-video:
    mkdir -p blood/target dist
    cd blood && BLOOD_HOST_CC="${BLOOD_HOST_CC:-${BLOOD_CC:-clang}}" BLOOD_CC="$PWD/cc.sh" blood build promo_video.main -o target/promo-video
    ./blood/target/promo-video --out-wav dist/bloodcheck_demo.wav --screenshots docs/screenshots --raw-rgba \
        | ffmpeg -y -loglevel warning -f rawvideo -pix_fmt rgba -s 1920x1080 -r 60 -i - -i dist/bloodcheck_demo.wav \
            -c:v libx264 -pix_fmt yuv420p -crf 18 -preset medium -movflags +faststart \
            -c:a aac -b:a 192k -shortest dist/bloodcheck_demo.mp4

# Install binaries, data, fonts, Chrome extension, desktop entry, and icons under PREFIX (default: ~/.local).
install PREFIX="$HOME/.local":
    install -Dm755 blood/target/bloodcheck "{{PREFIX}}/bin/bloodcheck"
    if [ -f blood/target/bloodcheck-chrome-sync ]; then install -Dm755 blood/target/bloodcheck-chrome-sync "{{PREFIX}}/bin/bloodcheck-chrome-sync"; fi
    install -d "{{PREFIX}}/share/bloodcheck/data"
    install -m644 blood/bloodcheck_app/data/*.json blood/bloodcheck_app/data/*.ndjson "{{PREFIX}}/share/bloodcheck/data/"
    install -d "{{PREFIX}}/share/bloodcheck/fonts"
    install -m644 blood/bloodcheck_app/assets/fonts/*.ttf "{{PREFIX}}/share/bloodcheck/fonts/"
    install -m644 blood/bloodcheck_app/assets/fonts/LICENSE.txt "{{PREFIX}}/share/bloodcheck/fonts/"
    install -d "{{PREFIX}}/share/bloodcheck/extensions/chrome-sync"
    cp -r extensions/chrome-sync/. "{{PREFIX}}/share/bloodcheck/extensions/chrome-sync/"
    install -Dm644 packaging/bloodcheck.desktop "{{PREFIX}}/share/applications/bloodcheck.desktop"
    install -Dm644 packaging/bloodcheck.png "{{PREFIX}}/share/icons/hicolor/256x256/apps/bloodcheck.png"
    install -Dm644 extensions/chrome-sync/icons/icon128.png "{{PREFIX}}/share/icons/hicolor/128x128/apps/bloodcheck.png"
    install -Dm644 extensions/chrome-sync/icons/icon48.png "{{PREFIX}}/share/icons/hicolor/48x48/apps/bloodcheck.png"
    install -Dm644 extensions/chrome-sync/icons/icon16.png "{{PREFIX}}/share/icons/hicolor/16x16/apps/bloodcheck.png"
    install -Dm644 packaging/bloodcheck.png "{{PREFIX}}/share/pixmaps/bloodcheck.png"
    command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -f -t "{{PREFIX}}/share/icons/hicolor" >/dev/null 2>&1 || true
    command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "{{PREFIX}}/share/applications" >/dev/null 2>&1 || true
