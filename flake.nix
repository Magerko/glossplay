{
  description = "Glossplay: a video player for language learners, with dual subtitles, live transcription, word lookup, Anki and voice-over";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAll (pkgs: rec {
        glossplay = pkgs.callPackage ./packaging/nix/package.nix { };
        default = glossplay;
      });

      apps = forAll (pkgs: {
        default = {
          type = "app";
          program = nixpkgs.lib.getExe self.packages.${pkgs.stdenv.hostPlatform.system}.glossplay;
          meta.description = "Start Glossplay";
        };
      });

      # cargo, clippy and the libraries the player loads at run time, for working on it:
      # `nix develop`, then `cargo run`.
      devShells = forAll (
        pkgs:
        let
          glossplay = self.packages.${pkgs.stdenv.hostPlatform.system}.glossplay;
        in
        {
          default = pkgs.mkShell {
            inputsFrom = [ glossplay ];
            packages = with pkgs; [
              cargo
              rustc
              clippy
              rustfmt
              rust-analyzer
              ffmpeg
            ];
            # libmpv, EGL, Wayland and X11 are opened at run time, not linked.
            shellHook = ''
              export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath glossplay.passthru.runtimeLibs}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
            '';
          };
        }
      );
    };
}
