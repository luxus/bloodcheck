#!/usr/bin/env bash
# Isolated Bloodshot runner for VEIN — Forged in Blood.
# Never modifies /home/luxus/projects/bloodcheck or /home/luxus/projects/bloodshot
# (except populating gitignored pkg/ and .toolchain/ via bloodshot setup).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
VEIN_FILM_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
REPO_ROOT="$(cd "$VEIN_FILM_DIR/.." && pwd)"
BLOODSHOT_DIR="${BLOODSHOT_DIR:-$REPO_ROOT/../bloodshot}"
BUILD_DIR="$VEIN_FILM_DIR/.build"
WS_DIR="$BUILD_DIR/bloodshot-ws"
BIN_DIR="$BUILD_DIR/bin"
ASSETS_DIR="$BUILD_DIR/assets"
LOCK_FILE="$BUILD_DIR/compile.lock"

# Re-exec inside the isolated flake devShell if not already there.
if [ "${IN_VEIN_FILM_SHELL:-0}" != "1" ]; then
  exec nix develop "path:$VEIN_FILM_DIR" --command "$0" "$@"
fi

# Ensure Nix Blood uses its matching Nix-store std-store.
unset BLOOD_STD_STORE
export BLOOD_BIN="${BLOOD_BIN:-$(command -v blood)}"
export BLOOD_CC="$VEIN_FILM_DIR/scripts/cc-wrapper.sh"
if [ -f "$WS_DIR/scripts/fonts-linux.conf" ]; then
  export FONTCONFIG_FILE="${FONTCONFIG_FILE:-$WS_DIR/scripts/fonts-linux.conf}"
elif [ -f "$BLOODSHOT_DIR/scripts/fonts-linux.conf" ]; then
  export FONTCONFIG_FILE="${FONTCONFIG_FILE:-$BLOODSHOT_DIR/scripts/fonts-linux.conf}"
fi
if [ -f /run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json ]; then
  export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json}"
fi

abs_path() {
  case "$1" in
    /*) printf '%s\n' "$1" ;;
    *) printf '%s/%s\n' "$PWD" "$1" ;;
  esac
}

cmd_setup() {
  if [ ! -d "$BLOODSHOT_DIR/pkg/ui" ] || [ ! -s "$BLOODSHOT_DIR/pkg/ui/linux/ui_linux.h" ]; then
    echo "film.sh setup: running bloodshot setup in $BLOODSHOT_DIR..." >&2
    "$BLOODSHOT_DIR/scripts/bloodshot" setup
  else
    echo "film.sh setup: $BLOODSHOT_DIR/pkg already populated." >&2
  fi
  local dirty
  dirty="$(git -C "$BLOODSHOT_DIR" status --porcelain)"
  if [ -n "$dirty" ]; then
    echo "film.sh setup: ERROR — $BLOODSHOT_DIR is not git-clean:" >&2
    echo "$dirty" >&2
    exit 1
  fi
  echo "film.sh setup: ok ($BLOODSHOT_DIR is git-clean)." >&2
}

cmd_stage() {
  mkdir -p "$BUILD_DIR" "$BIN_DIR" "$ASSETS_DIR"
  if [ ! -d "$BLOODSHOT_DIR/pkg/ui" ]; then
    cmd_setup
  fi

  if [ ! -d "$WS_DIR/src" ] || [ ! -d "$WS_DIR/pkg" ] || [ ! -d "$WS_DIR/tools" ]; then
    echo "film.sh stage: initializing $WS_DIR from $BLOODSHOT_DIR..." >&2
    mkdir -p "$WS_DIR"
    for item in workspace.blood scripts assets blood-lint.json pkg src tools; do
      rm -rf "$WS_DIR/$item"
      cp -a --reflink=auto "$BLOODSHOT_DIR/$item" "$WS_DIR/$item"
    done
    chmod -R u+w "$WS_DIR"
  fi

  # Sync vein_film/src/*.blood into staged flagship folder.
  mkdir -p "$WS_DIR/src/examples/flagship"
  for f in "$VEIN_FILM_DIR"/src/*.blood; do
    [ -f "$f" ] || continue
    cp -f "$f" "$WS_DIR/src/examples/flagship/$(basename "$f")"
  done

  # Stage Vein and SFX assets.
  mkdir -p "$ASSETS_DIR/screenshots" "$ASSETS_DIR/fonts" "$ASSETS_DIR/icons" "$ASSETS_DIR/sfx" "$ASSETS_DIR/brand"
  for f in "$REPO_ROOT"/docs/screenshots/*.png; do
    [ -f "$f" ] && cp -u "$f" "$ASSETS_DIR/screenshots/"
  done
  if [ -f "$REPO_ROOT/blood/vein_app/data/vein-logo.png" ]; then
    cp -u "$REPO_ROOT/blood/vein_app/data/vein-logo.png" "$ASSETS_DIR/brand/"
  fi
  for f in "$REPO_ROOT"/blood/vein_app/assets/fonts/Inter-*.ttf; do
    [ -f "$f" ] && cp -u "$f" "$ASSETS_DIR/fonts/"
  done
  for f in "$REPO_ROOT"/site/public/icons/*.png; do
    [ -f "$f" ] && cp -u "$f" "$ASSETS_DIR/icons/"
  done
  for f in "$BLOODSHOT_DIR"/assets/sfx/*.wav; do
    [ -f "$f" ] && cp -u "$f" "$ASSETS_DIR/sfx/"
  done

  # Expose staged assets at a short relative path inside WS_DIR.
  ln -sfn "$ASSETS_DIR" "$WS_DIR/vein_assets"
  # Ensure output directory exists inside workspace for films that write target/*.wav.
  mkdir -p "$WS_DIR/target"
}

resolve_target_entry() {
  local target="$1"
  local file=""
  if [ -f "$WS_DIR/src/examples/flagship/${target}.blood" ]; then
    file="$WS_DIR/src/examples/flagship/${target}.blood"
  else
    for f in "$WS_DIR"/src/examples/*/"${target}.blood"; do
      if [ -f "$f" ]; then
        file="$f"
        break
      fi
    done
  fi
  if [ -z "$file" ]; then
    echo "film.sh: unknown target '$target' (not found in $WS_DIR/src/examples/*/)" >&2
    exit 1
  fi
  local ns
  ns="$(awk '/^namespace[[:space:]]+/ { sub(/;$/, "", $2); print $2; exit }' "$file")"
  if [ -z "$ns" ]; then
    ns="bloodshot.${target}"
  fi
  printf '%s.main\n' "$ns"
}

build_entry() {
  local entry="$1"
  local out_bin="$2"
  mkdir -p "$BUILD_DIR" "$BIN_DIR"
  (
    exec 9>>"$LOCK_FILE"
    flock 9
    cd "$WS_DIR"
    local tmp_out="$out_bin.tmp.$$"
    BLOOD_CC="$BLOOD_CC" "$BLOOD_BIN" build "$entry" -o "$tmp_out"
    mv -f "$tmp_out" "$out_bin"
  )
}

cmd_build() {
  local target="${1:-vein_legend}"
  cmd_stage
  local entry
  entry="$(resolve_target_entry "$target")"
  echo "film.sh build: $entry -> $BIN_DIR/$target" >&2
  build_entry "$entry" "$BIN_DIR/$target"
}

cmd_verify() {
  cmd_build vein_legend
  cd "$WS_DIR"
  exec "$BIN_DIR/vein_legend" --lint "$@"
}

cmd_stills() {
  if [ $# -lt 1 ]; then
    echo "usage: film.sh stills <out_dir> --at <frames> [flags...]" >&2
    exit 2
  fi
  local out_dir
  out_dir="$(abs_path "$1")"
  shift
  mkdir -p "$out_dir"
  cmd_build vein_legend
  cd "$WS_DIR"
  exec "$BIN_DIR/vein_legend" --stills "$out_dir" "$@"
}

cmd_render() {
  local out_mp4="$VEIN_FILM_DIR/out/vein_legendary.mp4"
  if [ $# -ge 1 ] && [ "${1#-}" = "$1" ]; then
    out_mp4="$(abs_path "$1")"
    shift
  fi
  mkdir -p "$(dirname "$out_mp4")"
  cmd_build vein_legend
  cd "$WS_DIR"
  exec "$BIN_DIR/vein_legend" --render "$out_mp4" --backend ffmpeg "$@"
}

cmd_qa() {
  cmd_stage
  echo "film.sh qa: building bloodshot.qa_cli.main -> $BIN_DIR/qa" >&2
  build_entry "bloodshot.qa_cli.main" "$BIN_DIR/qa"
  cd "$WS_DIR"
  exec "$BIN_DIR/qa" "$@"
}

cmd_test() {
  cmd_stage
  local test_file="$WS_DIR/src/examples/flagship/vein_legend_tests.blood"
  if [ ! -f "$test_file" ]; then
    echo "film.sh test: no vein_legend_tests.blood found; nothing to run." >&2
    exit 0
  fi
  (
    exec 9>>"$LOCK_FILE"
    flock 9
    cd "$WS_DIR"
    BLOOD_CC="$BLOOD_CC" "$BLOOD_BIN" test "src/examples/flagship/vein_legend_tests.blood" "$@"
  )
}

cmd_catalog() {
  cmd_stage
  echo "film.sh catalog: building tools.catalog.main -> $BIN_DIR/tool-catalog" >&2
  build_entry "tools.catalog.main" "$BIN_DIR/tool-catalog"
  cd "$WS_DIR"
  exec "$BIN_DIR/tool-catalog" "$@"
}

cmd_example() {
  if [ $# -lt 1 ]; then
    echo "usage: film.sh example <name> [args...]" >&2
    exit 2
  fi
  local name="$1"
  shift
  cmd_build "$name"
  cd "$WS_DIR"
  exec "$BIN_DIR/$name" "$@"
}

sub="${1:-help}"
shift || true

case "$sub" in
  setup) cmd_setup "$@" ;;
  stage) cmd_stage "$@" ;;
  build) cmd_build "$@" ;;
  verify) cmd_verify "$@" ;;
  stills) cmd_stills "$@" ;;
  render) cmd_render "$@" ;;
  qa) cmd_qa "$@" ;;
  test) cmd_test "$@" ;;
  catalog) cmd_catalog "$@" ;;
  example) cmd_example "$@" ;;
  help|--help|-h)
    cat <<'USAGE'
usage: vein_film/scripts/film.sh <subcommand> [args...]

Subcommands:
  setup                       Populate ../bloodshot/pkg via bloodshot setup & verify git-clean
  stage                       Copy Bloodshot workspace to .build/bloodshot-ws and stage Vein assets
  build [target]              Build bloodshot.<target>.main (default: vein_legend)
  verify [flags...]           Build vein_legend and run --lint
  stills <dir> --at <frames>  Build vein_legend and render stills to <dir>
  render [out.mp4] [flags...] Build vein_legend and render 1080p60 MP4 via ffmpeg backend
  qa [args...]                Build and run bloodshot.qa_cli.main
  test [flags...]             Run blood test on vein_legend_tests.blood if present
  catalog <query> [flags...]  Build and run tools.catalog.main
  example <name> [args...]    Build and run a Bloodshot example in staged workspace
USAGE
    ;;
  *)
    echo "film.sh: unknown subcommand '$sub'" >&2
    exit 2
    ;;
esac
