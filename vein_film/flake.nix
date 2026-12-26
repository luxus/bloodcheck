{
  description = "VEIN — Forged in Blood (isolated Bloodshot promo film environment)";

  nixConfig = {
    extra-substituters = [
      "https://luxus.cachix.org"
      "https://nix-community.cachix.org"
    ];
    extra-trusted-public-keys = [
      "luxus.cachix.org-1:eW/nJy5bZow2D3wf59qy7a9mfiZNjshIK/BozwgIlLU="
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
    ];
  };

  inputs = {
    blood-nix.url = "github:grisetio/blood-nix/40f6e6e652f96ac43daf1692b8e2359e31df7a5c";
    nixpkgs.follows = "blood-nix/nixpkgs";
  };

  outputs =
    { self, blood-nix, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f system nixpkgs.legacyPackages.${system});
    in
    {
      devShells = forAllSystems (system: pkgs:
        let
          bloodUi = blood-nix.packages.${system}.blood-ui;
          filmBuildInputs = [
            bloodUi
            pkgs.ffmpeg_8
            pkgs.ffmpeg_8.dev
            pkgs.libGLU
            pkgs.libGLU.dev
            pkgs.fribidi
            pkgs.fribidi.dev
            pkgs.libexif
            pkgs.cairo
            pkgs.cairo.dev
            pkgs.zlib
            pkgs.zlib.dev
            pkgs.libpng
            pkgs.libpng.dev
            pkgs.harfbuzz
            pkgs.harfbuzz.dev
            pkgs.fontconfig
            pkgs.fontconfig.dev
            pkgs.freetype
            pkgs.freetype.dev
            pkgs.icu
            pkgs.libxkbcommon
            pkgs.libxkbcommon.dev
            pkgs.wayland
            pkgs.wayland.dev
            pkgs.libxcb
            pkgs.libxcb.dev
            pkgs.vulkan-loader
            pkgs.shaderc
          ];
        in
        {
          default = blood-nix.lib.${system}.mkDevShell {
            src = ./.;
            buildInputs = filmBuildInputs;
            packages = [
              pkgs.rsync
              pkgs.pkg-config
              pkgs.util-linux
              pkgs.file
              pkgs.curl
              pkgs.jq
              pkgs.noto-fonts
              pkgs.dejavu_fonts
              pkgs.liberation_ttf
            ];
            shellHook = ''
              export IN_VEIN_FILM_SHELL=1
              export VEIN_WGPU_INCLUDE="${bloodUi.dev}/include"
              export VEIN_WGPU_LIB="${bloodUi}/lib"
              export WGPU_HOME="${bloodUi}"
              export BLOOD_BIN="$(command -v blood)"
              unset BLOOD_STD_STORE
              if [ -f /run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json ]; then
                export VK_ICD_FILENAMES=/run/opengl-driver/share/vulkan/icd.d/nvidia_icd.json
              fi
              export BLOOD_HOST_CC="''${BLOOD_HOST_CC:-clang}"
              echo "vein_film shell ready (Blood: $BLOOD_BIN, wgpu: $VEIN_WGPU_LIB)"
            '';
          };
        });
    };
}
