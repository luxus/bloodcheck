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
      version = "0.3.0";
      bloodVersion = "0.0.22";
      bloodRev = "0d07ddcf89721ce27cff19f8a346029fc0f28937";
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

      mkBloodcheck =
        pkgs:
        let
          bloodSrc = pkgs.fetchFromGitHub {
            owner = "anomalyco";
            repo = "blood";
            rev = bloodRev;
            hash = "sha256-cKTClYp7lGg7g7yUDybvZFtJP488VRgGp9hx7z3NXhI=";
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
            for d in audio color http image motion regex schedule svg timeline tls toml verify xml; do
              cp -r "${bloodSrc}/pkg/$d" "blood/pkg/$d"
            done
            chmod -R u+w blood/pkg
            python3 - <<'PY'
            import pathlib, re
            for rel in [
                "blood/bloodcheck_app/package.blood",
                "blood/bloodcheck_core/package.blood",
                "blood/bloodcheck_tool/package.blood",
                "blood/promo_video/package.blood",
            ]:
                p = pathlib.Path(rel)
                text = p.read_text()
                text = re.sub(r",?\s*source:\s*\.Git\s*\{[^}]*\}", "", text)
                p.write_text(text)
            ws = pathlib.Path("blood/workspace.blood")
            wt = ws.read_text()
            extra = [
                '"pkg/audio"', '"pkg/audio/sfx"', '"pkg/color"', '"pkg/http"',
                '"pkg/image"', '"pkg/motion"', '"pkg/regex"', '"pkg/schedule"',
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
          pname = "bloodcheck";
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
            export BLOODCHECK_WGPU_PREFIX="${wgpuNative}"
            export BLOOD_HOST_CC="${pkgs.clang}/bin/clang"
            mkdir -p blood/target
            ${vendorBloodPkgsCmd}

            cd blood
            BLOOD_CC="$PWD/scripts/ui-cc.sh" blood build bloodcheck_app.main -o target/bloodcheck
            BLOOD_CC="$PWD/cc.sh" blood build bloodcheck_chrome_sync.main -o target/bloodcheck-chrome-sync
            cd ..
            runHook postBuild
          '';

          installPhase = ''
            runHook preInstall
            mkdir -p "$out/bin" "$out/lib" \
              "$out/share/bloodcheck/data" \
              "$out/share/bloodcheck/fonts" \
              "$out/share/bloodcheck/extensions/chrome-sync" \
              "$out/share/applications" \
              "$out/share/icons/hicolor/256x256/apps" \
              "$out/share/icons/hicolor/128x128/apps" \
              "$out/share/icons/hicolor/48x48/apps" \
              "$out/share/icons/hicolor/16x16/apps" \
              "$out/share/pixmaps"

            install -Dm755 blood/target/bloodcheck "$out/bin/bloodcheck"
            install -Dm755 blood/target/bloodcheck-chrome-sync "$out/bin/bloodcheck-chrome-sync"
            install -Dm755 "${wgpuNative}/lib/libwgpu_native.so" "$out/lib/libwgpu_native.so"
            install -m644 blood/bloodcheck_app/data/*.json blood/bloodcheck_app/data/*.ndjson "$out/share/bloodcheck/data/"
            install -m644 blood/bloodcheck_app/assets/fonts/*.ttf blood/bloodcheck_app/assets/fonts/LICENSE.txt "$out/share/bloodcheck/fonts/"
            cp -r extensions/chrome-sync/. "$out/share/bloodcheck/extensions/chrome-sync/"
            install -Dm644 packaging/bloodcheck.desktop "$out/share/applications/bloodcheck.desktop"
            install -Dm644 packaging/bloodcheck.png "$out/share/icons/hicolor/256x256/apps/bloodcheck.png"
            install -Dm644 extensions/chrome-sync/icons/icon128.png "$out/share/icons/hicolor/128x128/apps/bloodcheck.png"
            install -Dm644 extensions/chrome-sync/icons/icon48.png "$out/share/icons/hicolor/48x48/apps/bloodcheck.png"
            install -Dm644 extensions/chrome-sync/icons/icon16.png "$out/share/icons/hicolor/16x16/apps/bloodcheck.png"
            install -Dm644 packaging/bloodcheck.png "$out/share/pixmaps/bloodcheck.png"

            patchelf --set-rpath "$out/lib:${libPath}" "$out/bin/bloodcheck"
            wrapProgram "$out/bin/bloodcheck" \
              --set-default BLOODCHECK_DATA "$out/share/bloodcheck/data" \
              --suffix LD_LIBRARY_PATH : "$out/lib:${libPath}" \
              --suffix PATH : "${binPath}"
            runHook postInstall
          '';

          meta = with pkgs.lib; {
            description = "Native Path of Exile 2 price checker written in Blood";
            homepage = "https://github.com/luxus/bloodcheck";
            license = licenses.mit;
            mainProgram = "bloodcheck";
            platforms = [ "x86_64-linux" ];
          };
        };
    in
    {
      packages = forLinux (pkgs: rec {
        bloodcheck = mkBloodcheck pkgs;
        default = bloodcheck;
      });

      apps = forLinux (pkgs: {
        default = {
          type = "app";
          program = "${mkBloodcheck pkgs}/bin/bloodcheck";
        };
      });

      overlays.default = final: _prev: {
        bloodcheck = mkBloodcheck final;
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
              echo "bloodcheck — Blood + pkg/ui"
              echo "just ci        — check, test, guards"
              echo "just blood-app — build the overlay"
            '';
          };
        }
      );
    };
}
