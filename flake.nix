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
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs =
    { self, nixpkgs }:
    let
      version = "0.5.1";
      bloodVersion = "0.0.22";
      bloodRev = "08618a7c632b406c9baa69cd545212b9c7b51a90";
      wgpuVersion = "v29.0.1.1";

      forLinux = f:
        nixpkgs.lib.genAttrs [ "x86_64-linux" ] (
          system: f (import nixpkgs { inherit system; })
        );

      forAllSystems = f:
        nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (
          system: f (import nixpkgs { inherit system; })
        );

      runtimeLibs =
        pkgs: with pkgs; [
          wayland
          libxkbcommon
          fontconfig.lib
          freetype
          harfbuzz
          libxcb
          vulkan-loader
          mesa
          systemdLibs
          dbus.lib
        ];

      buildDeps =
        pkgs: with pkgs; [
          pkg-config
          fontconfig
          freetype
          harfbuzz
          libxkbcommon
          libxcb
          xorgproto
          wayland
          vulkan-loader
          dbus
          clang
          lld
          mold
        ];

      mkVein =
        pkgs:
        let
          bloodSrc = pkgs.fetchFromGitHub {
            owner = "anomalyco";
            repo = "blood";
            rev = bloodRev;
            hash = "sha256-P3CaYWHyxmCEOoQ3k8mxOT/5pm4ogKKkumXogTSp+JM=";
          };

          bloodToolchain = pkgs.stdenv.mkDerivation {
            pname = "blood-bin";
            version = bloodVersion;
            src = pkgs.fetchurl {
              url = "https://github.com/anomalyco/blood/releases/download/v${bloodVersion}/blood-${bloodVersion}-linux-x86_64.tar.gz";
              hash = "sha256-8hiUUldZZ/ANdU6KnGfcapFfnY6BELZVFNz1JUfiC3s=";
            };
            nativeBuildInputs = [ pkgs.patchelf pkgs.clang pkgs.lld ];
            dontFixup = true;
            dontUnpack = true;
            installPhase = ''
              mkdir -p "$out/bin"
              tar -xzf "$src" -C "$out/bin" blood
              chmod +x "$out/bin/blood"
              patchelf --set-interpreter "${pkgs.stdenv.cc.bintools.dynamicLinker}" "$out/bin/blood"
              export HOME="$TMPDIR"
              export BLOOD_STD_STORE=0
              export BLOOD_DIRECT_LD=0
              export BLOOD_CC="${pkgs.clang}/bin/clang"
              export BLOOD_JOBS="$NIX_BUILD_CORES"
              export BLOOD_THREADS="$NIX_BUILD_CORES"
              cp -R "${bloodSrc}" "$TMPDIR/blood-src"
              chmod -R u+w "$TMPDIR/blood-src"
              (cd "$TMPDIR/blood-src" && "$out/bin/blood" build --std-store "$out/bin/std-store")
            '';
          };

          wgpuNative = pkgs.stdenv.mkDerivation {
            pname = "wgpu-native";
            version = wgpuVersion;
            src = pkgs.fetchzip {
              url = "https://github.com/gfx-rs/wgpu-native/releases/download/${wgpuVersion}/wgpu-linux-x86_64-release.zip";
              hash = "sha256-/EJ6yy1PETqcny5d2ZM2ZJ5VgVTDvqGaSSmIvqamcwM=";
              stripRoot = false;
            };
            nativeBuildInputs = [ pkgs.autoPatchelfHook ];
            buildInputs = [ pkgs.stdenv.cc.cc.lib pkgs.vulkan-loader pkgs.wayland pkgs.libxcb ];
            installPhase = ''
              mkdir -p "$out"
              cp -r include lib "$out/"
            '';
          };

          vendorBloodPkgsCmd = ''
            mkdir -p blood/pkg
            for d in audio color fuzzy html http image motion noise regex schedule svg timeline tls toml verify xml; do
              cp -r "${bloodSrc}/pkg/$d" "blood/pkg/$d"
            done
            chmod -R u+w blood/pkg
            python3 - <<'PY'
            import pathlib, re
            for rel in [
                "blood/vein_app/package.blood",
                "blood/vein_overlay/package.blood",
                "blood/vein_core/package.blood",
                "blood/vein_tool/package.blood",
                "blood/promo_video/package.blood",
            ]:
                p = pathlib.Path(rel)
                text = p.read_text()
                text = re.sub(r",?\s*source:\s*\.Git\s*\{[^}]*\}", "", text)
                p.write_text(text)
            ws = pathlib.Path("blood/workspace.blood")
            wt = ws.read_text()
            extra = [
                '"pkg/audio"', '"pkg/audio/sfx"', '"pkg/color"', '"pkg/fuzzy"', '"pkg/html"', '"pkg/http"',
                '"pkg/image"', '"pkg/motion"', '"pkg/noise"', '"pkg/regex"', '"pkg/schedule"',
                '"pkg/svg"', '"pkg/timeline"', '"pkg/tls"', '"pkg/tls/io"',
                '"pkg/toml"', '"pkg/verify"', '"pkg/xml"',
            ]
            ins = ",\n        ".join(extra) + ",\n    ]"
            wt = wt.replace("    ]", "        " + ins, 1)
            ws.write_text(wt)
            PY
            rm -f blood/package.lock
          '';

          libPath = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
          binPath = pkgs.lib.makeBinPath [ pkgs.wl-clipboard pkgs.xclip pkgs.xdg-utils ];
        in
        pkgs.stdenv.mkDerivation {
          pname = "vein";
          inherit version;
          src = self;

          nativeBuildInputs = [
            bloodToolchain
            pkgs.python3
            pkgs.makeWrapper
            pkgs.patchelf
            pkgs.pkg-config
            pkgs.clang
            pkgs.lld
            pkgs.file
          ];
          buildInputs = buildDeps pkgs ++ [ wgpuNative ];

          dontUseCmakeConfigure = true;
          dontUseMesonConfigure = true;

          buildPhase = ''
            runHook preBuild
            export HOME="$TMPDIR"
            export XDG_CACHE_HOME="$TMPDIR/cache"
            export BLOOD_STD_STORE="${bloodToolchain}/bin/std-store"
            export BLOOD_DIRECT_LD=0
            export VEIN_WGPU_PREFIX="${wgpuNative}"
            export BLOOD_HOST_CC="${pkgs.clang}/bin/clang"
            mkdir -p blood/target
            ${vendorBloodPkgsCmd}

            cd blood
            BLOOD_CC="$PWD/scripts/ui-cc.sh" blood build vein_app.main -o target/vein
            BLOOD_CC="$PWD/cc.sh" blood build vein_chrome_sync.main -o target/vein-chrome-sync
            cd ..
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            mkdir -p "$out/bin" "$out/lib" \
              "$out/share/vein/data" \
              "$out/share/vein/data/locales" \
              "$out/share/vein/fonts" \
              "$out/share/vein/extensions/chrome-sync" \
              "$out/share/applications" \
              "$out/share/icons/hicolor/256x256/apps" \
              "$out/share/icons/hicolor/128x128/apps" \
              "$out/share/icons/hicolor/48x48/apps" \
              "$out/share/icons/hicolor/16x16/apps" \
              "$out/share/pixmaps"

            install -Dm755 blood/target/vein "$out/bin/vein"
            install -Dm755 blood/target/vein-chrome-sync "$out/bin/vein-chrome-sync"
            install -Dm755 "${wgpuNative}/lib/libwgpu_native.so" "$out/lib/libwgpu_native.so"
            install -m644 blood/vein_app/data/*.json blood/vein_app/data/*.ndjson blood/vein_app/data/*.png "$out/share/vein/data/"
            install -m644 blood/vein_app/data/locales/*.json "$out/share/vein/data/locales/"
            install -m644 blood/vein_app/assets/fonts/*.ttf blood/vein_app/assets/fonts/LICENSE.txt "$out/share/vein/fonts/"
            cp -r extensions/chrome-sync/. "$out/share/vein/extensions/chrome-sync/"
            install -Dm644 packaging/vein.desktop "$out/share/applications/vein.desktop"
            install -Dm644 packaging/vein.png "$out/share/icons/hicolor/256x256/apps/vein.png"
            install -Dm644 extensions/chrome-sync/icons/icon128.png "$out/share/icons/hicolor/128x128/apps/vein.png"
            install -Dm644 extensions/chrome-sync/icons/icon48.png "$out/share/icons/hicolor/48x48/apps/vein.png"
            install -Dm644 extensions/chrome-sync/icons/icon16.png "$out/share/icons/hicolor/16x16/apps/vein.png"
            install -Dm644 packaging/vein.png "$out/share/pixmaps/vein.png"

            patchelf --set-rpath "$out/lib:${libPath}" "$out/bin/vein"
            wrapProgram "$out/bin/vein" \
              --set-default VEIN_DATA "$out/share/vein/data" \
              --suffix LD_LIBRARY_PATH : "$out/lib:${libPath}" \
              --suffix PATH : "${binPath}"
            runHook postInstall
          '';

          meta = with pkgs.lib; {
            description = "Native Path of Exile 2 price checker written in Blood";
            homepage = "https://github.com/luxus/vein";
            license = licenses.mit;
            mainProgram = "vein";
            platforms = [ "x86_64-linux" ];
          };
        };
    in
    {
      packages = forLinux (pkgs: rec {
        vein = mkVein pkgs;
        default = vein;
      });

      apps = forLinux (pkgs: rec {
        vein = {
          type = "app";
          program = "${mkVein pkgs}/bin/vein";
        };
        default = vein;
      });

      overlays.default = final: _prev: {
        vein = mkVein final;
      };

      devShells = forAllSystems (
        pkgs:
        let
          dlopenPath = pkgs.lib.makeLibraryPath (runtimeLibs pkgs);
        in
        {
          default = pkgs.mkShell {
            packages = [
              pkgs.git
              pkgs.just
              pkgs.wl-clipboard
              pkgs.xclip
              pkgs.xdg-utils
            ] ++ buildDeps pkgs;

            shellHook = ''
              export LD_LIBRARY_PATH="${dlopenPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
              echo "Vein — PoE 2 Price Checker written in Blood"
              echo "just ci        — check, test, guards"
              echo "just vein-app  — build the overlay"
            '';
          };
        }
      );
    };
}
