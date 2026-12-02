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
          "kiln-fleet-core-0.1.0" = "sha256-YMzEtqXeUcTiRZwva7Dc/+RLPVDPAjW8ZFu6VxnjvBs=";
          "kiln-rio-terminal-0.1.0" = "sha256-YMzEtqXeUcTiRZwva7Dc/+RLPVDPAjW8ZFu6VxnjvBs=";
          "kiln-ui-core-0.1.0" = "sha256-YMzEtqXeUcTiRZwva7Dc/+RLPVDPAjW8ZFu6VxnjvBs=";
        };
      };
      kilnCockpitGui = pkgs.rustPlatform.buildRustPackage {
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
      packages.${system}.default = kilnCockpitGui;
      checks.${system}.octet-deny-all = octetDenyAll;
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
