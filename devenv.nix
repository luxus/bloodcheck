{ pkgs, lib, ... }:
let
  dlopenLibs = lib.makeLibraryPath [
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.fontconfig.lib
    pkgs.vulkan-loader
    pkgs.mesa
  ];
in
{
  packages = [
    pkgs.git
    pkgs.just
    pkgs.clang
    pkgs.lld
    pkgs.pkg-config
    pkgs.wayland
    pkgs.libxkbcommon
    pkgs.libxcb
    pkgs.xorgproto
    pkgs.harfbuzz
    pkgs.freetype
    pkgs.fontconfig
    pkgs.vulkan-loader
    pkgs.mesa
    pkgs.ffmpeg
  ];

  env = {
    LD_LIBRARY_PATH = dlopenLibs;
  };

  enterShell = ''
    echo "bloodcheck — Blood + pkg/ui"
    echo "just blood-app   — build the overlay (needs wgpu-native v29)"
    echo "just ci          — check, test, guards"
  '';
}
