{
  description = "Vein — native Path of Exile 2 price checker written in Blood";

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
    blood-nix.url = "github:grisetio/blood-nix/v0.4.0";
    nixpkgs.follows = "blood-nix/nixpkgs";
  };

  outputs =
    { self, blood-nix, nixpkgs }:
    let
      version = "0.7.0";
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system: f system nixpkgs.legacyPackages.${system});

      mkVein =
        system: pkgs:
        let
          bloodLib = blood-nix.lib.${system};
          bloodUi = blood-nix.packages.${system}.blood-ui;
          binPath = pkgs.lib.makeBinPath [ pkgs.wl-clipboard pkgs.xclip pkgs.xdg-utils ];
        in
        bloodLib.buildBloodPackage {
          pname = "vein";
          inherit version;
          src = ./blood;
          entry = "vein_app.main";
          release = true;
          doCheck = true;

          nativeBuildInputs = [ pkgs.makeWrapper ];
          buildInputs = [ bloodUi pkgs.dbus ];

          postBuild = ''
            blood build vein_chrome_sync.main --release -o "$TMPDIR/blood-out/bin/vein-chrome-sync"
          '';

          postInstall = ''
            install -Dm755 "$TMPDIR/blood-out/bin/vein-chrome-sync" "$out/bin/vein-chrome-sync"
            mkdir -p \
              "$out/share/vein/data/locales" \
              "$out/share/vein/fonts" \
              "$out/share/vein/extensions/chrome-sync" \
              "$out/share/applications" \
              "$out/share/icons/hicolor/256x256/apps" \
              "$out/share/icons/hicolor/128x128/apps" \
              "$out/share/icons/hicolor/48x48/apps" \
              "$out/share/icons/hicolor/16x16/apps" \
              "$out/share/pixmaps"
            install -m644 vein_app/data/*.json vein_app/data/*.ndjson vein_app/data/*.png "$out/share/vein/data/"
            install -m644 vein_app/data/locales/*.json "$out/share/vein/data/locales/"
            install -m644 vein_app/assets/fonts/*.ttf vein_app/assets/fonts/LICENSE.txt "$out/share/vein/fonts/"
            cp -r ${./extensions/chrome-sync}/. "$out/share/vein/extensions/chrome-sync/"
            install -Dm644 ${./packaging/vein.desktop} "$out/share/applications/vein.desktop"
            install -Dm644 ${./packaging/vein.png} "$out/share/icons/hicolor/256x256/apps/vein.png"
            install -Dm644 ${./extensions/chrome-sync/icons/icon128.png} "$out/share/icons/hicolor/128x128/apps/vein.png"
            install -Dm644 ${./extensions/chrome-sync/icons/icon48.png} "$out/share/icons/hicolor/48x48/apps/vein.png"
            install -Dm644 ${./extensions/chrome-sync/icons/icon16.png} "$out/share/icons/hicolor/16x16/apps/vein.png"
            install -Dm644 ${./packaging/vein.png} "$out/share/pixmaps/vein.png"

            wrapProgram "$out/bin/vein" \
              --set-default VEIN_DATA "$out/share/vein/data" \
              --suffix PATH : "${binPath}"
          '';

          meta = {
            description = "Native Path of Exile 2 price checker written in Blood";
            homepage = "https://github.com/luxus/vein";
            license = pkgs.lib.licenses.mit;
            mainProgram = "vein";
          };
        };
    in
    {
      packages = forAllSystems (system: pkgs: rec {
        vein = mkVein system pkgs;
        default = vein;
      });

      apps = forAllSystems (system: pkgs: rec {
        vein = {
          type = "app";
          program = "${mkVein system pkgs}/bin/vein";
        };
        default = vein;
      });

      overlays.default = final: _prev: {
        vein = mkVein final.stdenv.hostPlatform.system final;
      };

      devShells = forAllSystems (system: pkgs:
        let
          bloodUi = blood-nix.packages.${system}.blood-ui;
        in
        {
          default = blood-nix.lib.${system}.mkDevShell {
            src = ./blood;
            buildInputs = [ bloodUi pkgs.dbus ];
            packages = [
              pkgs.just
              pkgs.wl-clipboard
              pkgs.xclip
              pkgs.xdg-utils
              pkgs.pkg-config
              pkgs.file
            ];
            shellHook = ''
              export VEIN_WGPU_INCLUDE="${bloodUi.dev}/include"
              export VEIN_WGPU_LIB="${bloodUi}/lib"
              echo "Vein — PoE 2 Price Checker written in Blood"
              echo "just ci        — check, test, guards"
              echo "just vein-app  — build the overlay"
            '';
          };
        });
    };
}
