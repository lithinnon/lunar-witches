# Shared wiring: expose declarative AI skill pools on the NixOS config so every
# AI suite (pi, claude, antigravity) can symlink skills from read-only store
# paths instead of each maintaining its own copy or symlink farm.
{ inputs, ... }:

let
  sources = {
    mattpocock-skills = {
      src = inputs.mattpocock-skills;
      buckets = [
        "engineering"
        "productivity"
      ];
    };
    loom-skills = {
      src = inputs.loom-skills;
    };
    local-skills = {
      src = ./local-skills;
    };
  };
in
{
  flake.nixosModules.suite-ai-skills =
    {
      lib,
      pkgs,
      ...
    }:
    let
      mkPool =
        name:
        {
          src,
          buckets ? [ "" ],
        }:
        let
          pool = pkgs.callPackage ../../../pkgs/skill-pool {
            inherit name src buckets;
          };

          # Skill folder names, derived from the *source* (a pure store path during
          # eval), not from the built derivation output, so nothing has to be
          # built to read this list.
          names = builtins.concatLists (
            map (
              bucket:
              let
                dir = if bucket == "" then "${src}/skills" else "${src}/skills/${bucket}";
                entries = builtins.readDir dir;
              in
              builtins.filter (entry: entries.${entry} == "directory") (builtins.attrNames entries)
            ) buckets
          );
        in
        {
          inherit pool names;
        };
    in
    {
      options.services.ai-skills.pools = lib.mkOption {
        type = lib.types.attrsOf (
          lib.types.submodule {
            options = {
              pool = lib.mkOption {
                type = lib.types.path;
                description = "Flattened read-only skill pool (skills/<name>/SKILL.md).";
              };
              names = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                description = "Skill folder names in the pool.";
              };
            };
          }
        );
        default = { };
        description = "Registered read-only AI skill pools consumed by agent suites.";
      };

      config.services.ai-skills.pools = lib.mapAttrs mkPool sources;
    };
}
