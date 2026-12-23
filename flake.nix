{
  description = "bloodcheck — native Path of Exile 2 price checker for Linux";

  nixConfig = {
    extra-substituters = [
      "https://nix-community.cachix.org"
    ];
    extra-trusted-public-keys = [
      "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
    ];
  };

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
            }
          )
        );

      dlopenDeps =
        pkgs: with pkgs; [
          wayland
          libxkbcommon
          fontconfig.lib
          vulkan-loader
          mesa
        ];

      buildDeps =
        pkgs: with pkgs; [
          pkg-config
          fontconfig
          libxkbcommon
          wayland
          vulkan-loader
          mold
        ];
    in
    {
      devShells = forAllSystems (
        pkgs:
        let
          dlopenPath = pkgs.lib.makeLibraryPath (dlopenDeps pkgs);
        in
        {
          default = pkgs.mkShell {
            packages = [
              pkgs.git
              pkgs.just
            ] ++ buildDeps pkgs;

            shellHook = ''
              export LD_LIBRARY_PATH="${dlopenPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              echo "bloodcheck — Blood + pkg/ui"
              echo "just ci        — check, test, guards"
              echo "just blood-app — build the overlay"
            '';
          };
        }
      );
    };
}
