# Capability suite: Service Deck helper, config & declarative-default/mutable-override autostart generators
{ ... }:

{
  flake.nixosModules.suite-desktop-service-deck =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      # Derive system-scope autostart defaults directly from Home Manager's
      # programs.plasma-service-deck declarations (single source of truth).
      systemAutostartDefaults = lib.foldl' (
        acc: userCfg:
        let
          deck = userCfg.programs.plasma-service-deck or { };
          allSvcs =
            (lib.concatMap (g: g.services or [ ]) (deck.groups or [ ]))
            ++ ((deck.ungrouped or { }).services or [ ]);
          sysSvcs = lib.filter (s: (s.scope or "user") == "system" && (s.autostart or null) != null) allSvcs;
        in
        acc // lib.listToAttrs (map (s: lib.nameValuePair s.id s.autostart) sysSvcs)
      ) { } (lib.attrValues (config.home-manager.users or { }));

      systemDefaultsJson = pkgs.writeText "service-deck-system-autostart.json" (
        builtins.toJSON systemAutostartDefaults
      );

      # User-level systemd generator: reads plasma-service-deck.json defaults +
      # persisted ~/.local/state/service-deck/autostart.json overrides and emits
      # default.target.wants/<unit> symlinks without ever mutating Home Manager
      # unit files in ~/.config/systemd/user/.
      userAutostartGenerator =
        pkgs.writers.writePython3 "service-deck-user-autostart-generator"
          {
            flakeIgnore = [
              "E"
              "W"
            ];
          }
          ''
            import json
            import os
            import sys


            def load_json(path):
                try:
                    with open(path, "r", encoding="utf-8") as f:
                        data = json.load(f)
                        return data if isinstance(data, dict) else {}
                except Exception:
                    return {}


            def find_user_unit(unit_id, home, xdg_cfg):
                user = os.environ.get("USER") or os.path.basename(home)
                search_dirs = [
                    os.path.join(xdg_cfg, "systemd", "user"),
                    "/etc/systemd/user",
                    f"/etc/profiles/per-user/{user}/share/systemd/user",
                    "/run/current-system/sw/share/systemd/user",
                    "/usr/lib/systemd/user",
                ]
                for d in search_dirs:
                    p = os.path.join(d, unit_id)
                    if os.path.exists(p):
                        return p
                return None


            def main():
                if len(sys.argv) < 2:
                    return
                normal_dir = sys.argv[1]
                home = os.path.expanduser("~")
                xdg_cfg = os.environ.get("XDG_CONFIG_HOME") or os.path.join(home, ".config")
                xdg_state = os.environ.get("XDG_STATE_HOME") or os.path.join(home, ".local", "state")

                cfg = load_json(os.path.join(xdg_cfg, "plasma-service-deck.json"))
                overrides = load_json(os.path.join(xdg_state, "service-deck", "autostart.json"))

                services = []
                for grp in cfg.get("groups", []):
                    services.extend(grp.get("services", []))
                services.extend(cfg.get("ungrouped", {}).get("services", []))

                wants_dir = os.path.join(normal_dir, "default.target.wants")
                for svc in services:
                    if svc.get("scope", "user") == "system":
                        continue
                    default_val = svc.get("autostart")
                    if not isinstance(default_val, bool):
                        continue
                    unit_id = svc.get("id")
                    if not unit_id:
                        continue
                    override = overrides.get(unit_id)
                    enabled = override if isinstance(override, bool) else default_val
                    if not enabled:
                        continue
                    unit_path = find_user_unit(unit_id, home, xdg_cfg)
                    if not unit_path:
                        continue
                    os.makedirs(wants_dir, exist_ok=True)
                    link_path = os.path.join(wants_dir, unit_id)
                    if not os.path.lexists(link_path):
                        os.symlink(unit_path, link_path)


            if __name__ == "__main__":
                main()
          '';

      # System-level systemd generator: reads /etc/service-deck/system-autostart.json
      # defaults + persisted /persist/var/lib/service-deck/autostart.json (available
      # in Stage-1 before Stage-2 bind mounts) with /var/lib/service-deck fallback.
      systemAutostartGenerator =
        pkgs.writers.writePython3 "service-deck-system-autostart-generator"
          {
            flakeIgnore = [
              "E"
              "W"
            ];
          }
          ''
            import json
            import os
            import sys


            def load_json(path):
                try:
                    with open(path, "r", encoding="utf-8") as f:
                        data = json.load(f)
                        return data if isinstance(data, dict) else {}
                except Exception:
                    return {}


            def find_system_unit(unit_id):
                search_dirs = [
                    "/etc/systemd/system",
                    "/run/current-system/sw/lib/systemd/system",
                    "/usr/lib/systemd/system",
                ]
                for d in search_dirs:
                    p = os.path.join(d, unit_id)
                    if os.path.exists(p):
                        return p
                return None


            def main():
                if len(sys.argv) < 2:
                    return
                normal_dir = sys.argv[1]
                defaults = load_json("/etc/service-deck/system-autostart.json")
                if not defaults:
                    return

                override_path = (
                    "/persist/var/lib/service-deck/autostart.json"
                    if os.path.exists("/persist/var/lib/service-deck/autostart.json")
                    else "/var/lib/service-deck/autostart.json"
                )
                overrides = load_json(override_path)

                wants_dir = os.path.join(normal_dir, "multi-user.target.wants")
                for unit_id, default_val in defaults.items():
                    if not isinstance(default_val, bool):
                        continue
                    override = overrides.get(unit_id)
                    enabled = override if isinstance(override, bool) else default_val
                    if not enabled:
                        continue
                    unit_path = find_system_unit(unit_id)
                    if not unit_path:
                        continue
                    os.makedirs(wants_dir, exist_ok=True)
                    link_path = os.path.join(wants_dir, unit_id)
                    if not os.path.lexists(link_path):
                        os.symlink(unit_path, link_path)


            if __name__ == "__main__":
                main()
          '';

      # Privileged writer invoked via `sudo -A` (conduct) for system-scope autostart toggles.
      # Only accepts unit IDs declared in /etc/service-deck/system-autostart.json.
      systemAutostartSetter =
        pkgs.writers.writePython3Bin "service-deck-autostart-set"
          {
            flakeIgnore = [
              "E"
              "W"
            ];
          }
          ''
            import json
            import os
            import subprocess
            import sys


            def main():
                if len(sys.argv) != 3 or sys.argv[2] not in ("true", "false"):
                    print("Usage: service-deck-autostart-set <unit> <true|false>", file=sys.stderr)
                    sys.exit(2)

                unit_id = sys.argv[1]
                target = sys.argv[2] == "true"

                with open("/etc/service-deck/system-autostart.json", "r", encoding="utf-8") as f:
                    defaults = json.load(f)

                if unit_id not in defaults:
                    print(f"Unit {unit_id!r} is not managed by Service Deck system autostart", file=sys.stderr)
                    sys.exit(1)

                state_dir = "/var/lib/service-deck"
                state_path = os.path.join(state_dir, "autostart.json")
                os.makedirs(state_dir, exist_ok=True)

                overrides = {}
                if os.path.exists(state_path):
                    try:
                        with open(state_path, "r", encoding="utf-8") as f:
                            loaded = json.load(f)
                            if isinstance(loaded, dict):
                                overrides = loaded
                    except Exception:
                        overrides = {}

                if target == defaults[unit_id]:
                    overrides.pop(unit_id, None)
                else:
                    overrides[unit_id] = target

                tmp_path = state_path + ".tmp"
                with open(tmp_path, "w", encoding="utf-8") as f:
                    json.dump(overrides, f, indent=2, sort_keys=True)
                    f.write("\n")
                os.replace(tmp_path, state_path)

                subprocess.run(["systemctl", "daemon-reload"], check=True)


            if __name__ == "__main__":
                main()
          '';
    in
    {
      environment.etc."service-deck/system-autostart.json".source = systemDefaultsJson;
      environment.systemPackages = [ systemAutostartSetter ];

      systemd.user.generators."service-deck-autostart" = "${userAutostartGenerator}";
      systemd.generators."service-deck-autostart" = "${systemAutostartGenerator}";

      home-manager.sharedModules = [
        (
          {
            config,
            lib,
            pkgs,
            ...
          }:
          let
            cfg = config.programs.plasma-service-deck;

            serviceSubmodule = lib.types.submodule {
              options = {
                id = lib.mkOption {
                  type = lib.types.str;
                  example = "asusd.service";
                  description = "Systemd unit ID.";
                };
                display_id = lib.mkOption {
                  type = lib.types.nullOr lib.types.str;
                  default = null;
                  example = "kdeconnect.service";
                  description = "Optional display alias for the service unit ID.";
                };
                name = lib.mkOption {
                  type = lib.types.str;
                  example = "ASUS Control Daemon";
                  description = "Human-readable service title.";
                };
                scope = lib.mkOption {
                  type = lib.types.enum [
                    "user"
                    "system"
                  ];
                  default = "user";
                  description = "Systemd scope (user or system).";
                };
                autostart = lib.mkOption {
                  type = lib.types.nullOr lib.types.bool;
                  default = null;
                  description = "Declarative default autostart state when managed via Service Deck's persisted override generator. Null leaves autostart unmanaged/read-only.";
                };
              };
            };

            groupSubmodule = lib.types.submodule {
              options = {
                id = lib.mkOption {
                  type = lib.types.str;
                  example = "hardware";
                  description = "Group identifier.";
                };
                name = lib.mkOption {
                  type = lib.types.str;
                  example = "Hardware";
                  description = "Group display name.";
                };
                icon = lib.mkOption {
                  type = lib.types.str;
                  default = "package-x-generic";
                  example = "preferences-system-hardware";
                  description = "Freedesktop icon name for group header.";
                };
                services = lib.mkOption {
                  type = lib.types.listOf serviceSubmodule;
                  default = [ ];
                  description = "List of services monitored in this group.";
                };
              };
            };

            ungroupedSubmodule = lib.types.submodule {
              options = {
                name = lib.mkOption {
                  type = lib.types.str;
                  default = "Ungrouped";
                  description = "Section name for ungrouped services.";
                };
                icon = lib.mkOption {
                  type = lib.types.str;
                  default = "package-x-generic";
                  description = "Freedesktop icon name for ungrouped header.";
                };
                services = lib.mkOption {
                  type = lib.types.listOf serviceSubmodule;
                  default = [ ];
                  description = "List of ungrouped services monitored in the deck.";
                };
              };
            };

            formatService =
              svc:
              lib.filterAttrs (_: v: v != null) {
                id = svc.id;
                name = svc.name;
                scope = svc.scope;
                display_id = svc.display_id;
                autostart = svc.autostart;
              };

            formatGroup = grp: {
              id = grp.id;
              name = grp.name;
              icon = grp.icon;
              services = map formatService grp.services;
            };

            deckJson = {
              groups = map formatGroup cfg.groups;
              ungrouped = {
                name = cfg.ungrouped.name;
                icon = cfg.ungrouped.icon;
                services = map formatService cfg.ungrouped.services;
              };
            };
          in
          {
            options.programs.plasma-service-deck = {
              enable = lib.mkEnableOption "KDE Plasma Service Deck Widget configuration & helper";

              package = lib.mkOption {
                type = lib.types.package;
                default = pkgs.service-deck-helper;
                description = "service-deck-helper package providing the backend CLI/daemon.";
              };

              groups = lib.mkOption {
                type = lib.types.listOf groupSubmodule;
                default = [ ];
                description = "List of grouped services in Plasma Service Deck.";
              };

              ungrouped = lib.mkOption {
                type = ungroupedSubmodule;
                default = { };
                description = "Ungrouped services in Plasma Service Deck.";
              };
            };

            config = lib.mkIf cfg.enable {
              home.packages = [ cfg.package ];
              xdg.configFile."plasma-service-deck.json".text = builtins.toJSON deckJson;
            };
          }
        )
      ];
    };
}
