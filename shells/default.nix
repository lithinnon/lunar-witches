# Flake developer shells aggregator
{ lib, ... }:

{
  options.flake.lib = lib.mkOption {
    type = lib.types.lazyAttrsOf lib.types.raw;
    default = { };
    description = "Flake library functions";
  };

  config = {
    perSystem =
      { pkgs, ... }:
      let
        updatePkgs = pkgs.writeShellApplication {
          name = "update-pkgs";
          runtimeInputs = with pkgs; [
            aria2
            git
            nix
            python3
            uv
          ];
          text = ''
            exec python3 ${./update-pkgs.py} "$@"
          '';
        };

        flakeUpdate = pkgs.writeShellApplication {
          name = "flake-update";
          runtimeInputs = [ updatePkgs ];
          text = ''
            exec update-pkgs --flake "$@"
          '';
        };
      in
      {
        apps = {
          update = {
            type = "app";
            program = "${flakeUpdate}/bin/flake-update";
          };
          update-pkgs = {
            type = "app";
            program = "${updatePkgs}/bin/update-pkgs";
          };
        };

        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            nixd
            nixfmt-tree
            updatePkgs
          ];
          shellHook = ''
            if [ -d .githooks ]; then
              git config core.hooksPath .githooks 2>/dev/null || true
            fi
          '';
        };
      };
  };
}
