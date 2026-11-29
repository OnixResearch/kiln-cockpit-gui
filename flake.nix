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
      kilnCockpitGui = pkgs.rustPlatform.buildRustPackage {
        pname = "kiln-cockpit-gui";
        version = "0.1.0";
        src = ./.;
        cargoLock.lockFile = ./Cargo.lock;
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
