{
  description = "Native iced desktop GUI Steering Cockpit for Kiln Factory";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    octet-nixpkgs.url = "github:NixOS/nixpkgs/b7c2ada94fe99c15b0dbcf4d11fd7850b957a436";
    octet = {
      url = "github:OnixResearch/octet/cf04e894e53eb0947230118a086ef6066ddba38c";
      inputs.nixpkgs.follows = "octet-nixpkgs";
    };
  };

  outputs = { self, nixpkgs, octet, ... }:
    let
      system = "x86_64-linux";
      pkgs = import nixpkgs { inherit system; };
      runtimeLibs = with pkgs; [
        libGL
        libxkbcommon
        vulkan-loader
        wayland
        libx11
        libxcursor
        libxi
        libxrandr
      ];
      importCargoLock = pkgs.rustPlatform.importCargoLock.override {
        fetchgit = args:
          pkgs.fetchgit (args // {
            # OnixResearch/kiln commits .cairn/ and Nix test fixtures referencing
            # /nix/store paths that Nix forbids inside fixed-output derivations.
            postFetch = ''
              rm -rf "$out/.cairn" "$out/web/herdr-viewer/rio"
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/crates/kiln-fleet-core" -o -path "$out/vendor/rio" \) -prune -o -type l -exec rm -f {} +
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/crates/kiln-fleet-core" -o -path "$out/vendor/rio" \) -prune -o -type f -exec sed -i 's|/nix/store/|/nix/STORE/|g' {} +
            '';
          });
      };
      cargoDeps = importCargoLock {
        lockFile = ./Cargo.lock;
        outputHashes = {
          "kiln-fleet-core-0.1.0" = "sha256-9/4+MEvJSYpGMJS74YpKk8RAKChDG2VWCJfm1myYIPE=";
          "kiln-rio-terminal-0.1.0" = "sha256-9/4+MEvJSYpGMJS74YpKk8RAKChDG2VWCJfm1myYIPE=";
          "kiln-ui-core-0.1.0" = "sha256-9/4+MEvJSYpGMJS74YpKk8RAKChDG2VWCJfm1myYIPE=";
        };
      };
      kilnCockpitGuiCommon = {
        pname = "kiln-cockpit-gui";
        version = "0.1.0";
        src = ./.;
        inherit cargoDeps;
        nativeBuildInputs = [ pkgs.pkg-config pkgs.makeWrapper ];
        buildInputs = runtimeLibs;
        postInstall = ''
          wrapProgram $out/bin/kiln-cockpit-gui \
            --prefix LD_LIBRARY_PATH : "${pkgs.lib.makeLibraryPath runtimeLibs}"
          install -Dm644 ${./kiln-cockpit-gui.desktop} \
            $out/share/applications/kiln-cockpit-gui.desktop
        '';
        meta = with pkgs.lib; {
          description = "Native iced desktop GUI Steering Cockpit for Kiln Factory";
          mainProgram = "kiln-cockpit-gui";
          platforms = platforms.linux;
        };
      };
      # Host builds compile the desktop binary once without re-running the
      # release-mode headless UI Explorer test suite; full test coverage stays
      # in `checks.${system}.default`.
      kilnCockpitGui = pkgs.rustPlatform.buildRustPackage (
        kilnCockpitGuiCommon // { doCheck = false; }
      );
      kilnCockpitGuiCheck = pkgs.rustPlatform.buildRustPackage (
        kilnCockpitGuiCommon // {
          pname = "kiln-cockpit-gui-check";
          doCheck = true;
        }
      );
      kilnCockpitWeb = pkgs.stdenv.mkDerivation {
        pname = "kiln-cockpit-gui-web";
        version = "0.1.0";
        src = ./.;
        nativeBuildInputs = [
          pkgs.rustc
          pkgs.cargo
          pkgs.lld
          pkgs.wasm-bindgen-cli
          pkgs.binaryen
          pkgs.brotli
          pkgs.gzip
          pkgs.gnused
        ];
        buildPhase = ''
          runHook preBuild
          export CARGO_HOME="$PWD/.cargo-home"
          mkdir -p "$CARGO_HOME"
          sed \
            's|directory = "cargo-vendor-dir"|directory = "${cargoDeps}"|g' \
            "${cargoDeps}/.cargo/config.toml" > "$CARGO_HOME/config.toml"
          cargo build \
            --profile wasm-release \
            --target wasm32-unknown-unknown \
            --lib \
            --offline \
            --locked
          runHook postBuild
        '';
        installPhase = ''
          runHook preInstall
          mkdir -p "$out"
          wasm-bindgen \
            --target web \
            --out-dir "$out" \
            --no-typescript \
            target/wasm32-unknown-unknown/wasm-release/kiln_cockpit_gui.wasm
          wasm-opt -Oz \
            --enable-bulk-memory \
            --enable-mutable-globals \
            --enable-nontrapping-float-to-int \
            --enable-sign-ext \
            --enable-reference-types \
            --enable-multivalue \
            --strip-debug \
            --strip-producers \
            -o "$out/kiln_cockpit_gui_bg.opt.wasm" \
            "$out/kiln_cockpit_gui_bg.wasm"
          mv "$out/kiln_cockpit_gui_bg.opt.wasm" "$out/kiln_cockpit_gui_bg.wasm"
          install -Dm644 ${./web/index.html} "$out/index.html"
          asset_ver="$(sha256sum "$out/kiln_cockpit_gui.js" "$out/kiln_cockpit_gui_bg.wasm" | sha256sum | cut -c1-16)"
          sed -i \
            -e "s|\"./kiln_cockpit_gui\.js\"|\"./kiln_cockpit_gui.js?v=$asset_ver\"|g" \
            -e "s|\"./kiln_cockpit_gui_bg\.wasm\"|\"./kiln_cockpit_gui_bg.wasm?v=$asset_ver\"|g" \
            "$out/index.html"
          # Fail-closed build gate: forbid unversioned or mismatched JS/WASM asset URLs
          grep -Fq "\"./kiln_cockpit_gui.js?v=$asset_ver\"" "$out/index.html"
          grep -Fq "\"./kiln_cockpit_gui_bg.wasm?v=$asset_ver\"" "$out/index.html"
          ! grep -Fq '"./kiln_cockpit_gui.js"' "$out/index.html"
          ! grep -Fq '"./kiln_cockpit_gui_bg.wasm"' "$out/index.html"
          for asset in "$out/kiln_cockpit_gui_bg.wasm" "$out/kiln_cockpit_gui.js"; do
            brotli --best --keep --force "$asset"
            gzip --best --keep --force "$asset"
            test -s "$asset.br"
            test -s "$asset.gz"
            gzip -dc "$asset.gz" | cmp -s - "$asset"
            brotli -dc "$asset.br" | cmp -s - "$asset"
          done
          test -s "$out/index.html"
          test -s "$out/kiln_cockpit_gui.js"
          test -s "$out/kiln_cockpit_gui_bg.wasm"
          runHook postInstall
        '';
        meta = with pkgs.lib; {
          description = "WebAssembly iced browser Steering Cockpit bundle for Kiln Factory";
          platforms = platforms.linux;
        };
      };
      octetDenyAll =
        assert octet.rev == "cf04e894e53eb0947230118a086ef6066ddba38c";
        (octet.lib.mkConsumerCheck {
          inherit system;
          src = ./.;
          packages = [ "kiln-cockpit-gui" ];
          cargoExtraArgs = "--all-targets --ignore-rust-version --locked";
          cargoLock = null;
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = runtimeLibs;
        }).overrideAttrs (
          previous:
          let
            octetCommand = "${octet.packages.${system}.cargo-octet}/bin/cargo-octet check";
            octetNeedle = builtins.unsafeDiscardStringContext octetCommand;
            vendoredCommand = ''
              export CARGO_HOME="$PWD/.cargo-home"
              mkdir -p "$CARGO_HOME"
              ${pkgs.gnused}/bin/sed \
                's|directory = "cargo-vendor-dir"|directory = "${cargoDeps}"|g' \
                "${cargoDeps}/.cargo/config.toml" > "$CARGO_HOME/config.toml"
              ${octetCommand} \
            '';
          in
          {
            DYLINT_RUSTFLAGS = "--deny warnings";
            buildCommand =
              assert pkgs.lib.hasInfix octetNeedle previous.buildCommand;
              builtins.replaceStrings [ octetNeedle ] [ vendoredCommand ] previous.buildCommand;
          }
        );
    in
    {
      packages.${system} = {
        default = kilnCockpitGui;
        web = kilnCockpitWeb;
      };
      checks.${system} = {
        default = kilnCockpitGuiCheck;
        octet-deny-all = octetDenyAll;
      };
      apps.${system}.default = {
        type = "app";
        program = "${kilnCockpitGui}/bin/kiln-cockpit-gui";
      };
      devShells.${system}.default = pkgs.mkShell {
        packages = with pkgs; [
          rustc
          cargo
          pkg-config
        ] ++ runtimeLibs;
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath runtimeLibs;
      };
    };
}
