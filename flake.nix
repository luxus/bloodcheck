{
  description = "bargain_poe2 — native Path of Exile 2 price checker for Linux";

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
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    { self, nixpkgs, rust-overlay }:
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
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );

      toolchain =
        pkgs:
        pkgs.rust-bin.fromRustupToolchainFile "${self}/rust-toolchain.toml";

      dlopenDeps =
        pkgs: with pkgs; [
          wayland
          libxkbcommon
          fontconfig.lib
          vulkan-loader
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
              (toolchain pkgs)
              pkgs.git
              pkgs.just
              pkgs.cargo-nextest
              pkgs.python3
            ] ++ buildDeps pkgs;

            env = {
              CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
              CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS = "-C link-arg=-fuse-ld=mold";
            };

            shellHook = ''
              export LD_LIBRARY_PATH="${dlopenPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              echo "bargain_poe2 $(rustc --version)"
              echo "just ci   — scripts, fmt, clippy, test"
              echo "just run  — launch Hello-Overlay"
            '';
          };
        }
      );
    };
}
