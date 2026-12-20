{ pkgs, lib, ... }:
let
  dlopenLibs = lib.makeLibraryPath [
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.fontconfig.lib
    pkgs.vulkan-loader
  ];
in
{
  languages.rust = {
    enable = true;
    toolchainFile = ./rust-toolchain.toml;
  };

  packages = [
    pkgs.git
    pkgs.just
    pkgs.cargo-nextest
    pkgs.python3
    pkgs.mold
    pkgs.pkg-config
    pkgs.fontconfig
    pkgs.libxkbcommon
    pkgs.wayland
    pkgs.vulkan-loader
  ];

  env = {
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
  };

  enterShell = ''
    export LD_LIBRARY_PATH="${dlopenLibs}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
    echo "bargain_poe2 $(rustc --version)"
    echo "just ci   — scripts, fmt, clippy, test"
    echo "just run  — launch Hello-Overlay"
  '';

  enterTest = ''
    rustc --version
    just scripts
  '';
}
