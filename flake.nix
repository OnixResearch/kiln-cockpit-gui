{
  description = "Native iced desktop GUI Steering Cockpit for Kiln Factory";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  };

  outputs = { self, nixpkgs }:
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
              if [ -f "$out/vendor/rio/Cargo.toml" ]; then
                sed -i '/= { path = "\(teletypewriter\|rio-backend\|rio-window\|sugarloaf\|corcovado\|rio-grid\)"/d' "$out/vendor/rio/Cargo.toml"
                sed -i '/\(corcovado\|teletypewriter\|sugarloaf\|rio-window\) = { workspace = true/d' "$out/vendor/rio/librio/Cargo.toml" "$out/vendor/rio/rio-vt/Cargo.toml"
                sed -i 's/^default = \[.*\]/default = []/; s/^pty = \[.*\]/pty = []/; s/^renderer = \[.*\]/renderer = []/; s/^rio-window = \[.*\]/rio-window = []/; s/^wgpu = \[.*\]/wgpu = []/' "$out/vendor/rio/librio/Cargo.toml" "$out/vendor/rio/rio-vt/Cargo.toml"
              fi
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/vendor/rio" \) -prune -o -type l -exec rm -f {} +
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/vendor/rio" \) -prune -o -type f -exec sed -i 's|/nix/store/|/nix/STORE/|g' {} +
            '';
          });
      };
      kilnCockpitGui = pkgs.rustPlatform.buildRustPackage {
        pname = "kiln-cockpit-gui";
        version = "0.1.0";
        src = ./.;
        cargoDeps = importCargoLock {
          lockFile = ./Cargo.lock;
          outputHashes = {
            "kiln-ui-core-0.1.0" = "sha256-BYjQy8AG1PhvjXpSmg+kxC1EM2PjZ3tgMVNKj7IO4Ac=";
            "kiln-rio-terminal-0.1.0" = "sha256-mvOz6truaUwr4qfmLmpWkhcK6+eVh6TVRn4aNdGdt48=";
          };
        };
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
    in
    {
      packages.${system}.default = kilnCockpitGui;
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
