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
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/crates/kiln-fleet-core" -o -path "$out/vendor/rio" \) -prune -o -type l -exec rm -f {} +
              find "$out" \( -path "$out/crates/kiln-ui-core" -o -path "$out/crates/kiln-rio-terminal" -o -path "$out/crates/kiln-fleet-core" -o -path "$out/vendor/rio" \) -prune -o -type f -exec sed -i 's|/nix/store/|/nix/STORE/|g' {} +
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
            "kiln-fleet-core-0.1.0" = "sha256-5pYQMQKKMUmXM8GUn/Xn9Ll9ku7NX6q3i8/TPlM6sMk=";
            "kiln-rio-terminal-0.1.0" = "sha256-5pYQMQKKMUmXM8GUn/Xn9Ll9ku7NX6q3i8/TPlM6sMk=";
            "kiln-ui-core-0.1.0" = "sha256-5pYQMQKKMUmXM8GUn/Xn9Ll9ku7NX6q3i8/TPlM6sMk=";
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
