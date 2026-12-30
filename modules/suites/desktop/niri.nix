# Capability suite: Niri scrollable-tiling Wayland WM and composable minimal stack
{ self, ... }:

{
  flake.nixosModules.suite-desktop-niri =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = [
        self.nixosModules.suite-desktop-common
      ];

      config = {
        # - Upstream swaylock wraps GDK_PIXBUF_MODULE_FILE to librsvg's cache only,
        #   omitting webp-pixbuf-loader. Match swaybg's postInstall pattern so
        #   the .webp screen-locker background loads everywhere (system + HM).
        # - Drop unused cliphist contrib scripts (cliphist-fuzzel-img, cliphist-wofi-img, etc.)
        #   so cliphist does not pull fuzzel/resvg (43 MiB)/wofi/chafa into the closure.
        # - Silence xwayland-satellite default INFO/DEBUG window-property log spam (RUST_LOG=warn).
        # - Fix blueman's dbusmenu GetGroupProperties omitting root ID 0, which caused Waybar's
        #   libdbusmenu-glib tray to spam "Unable to replace properties on 0" every ~20s.
        # - Build file-roller without the unused Nautilus extension (-Dnautilus-actions=disabled)
        #   so it does not pull nautilus/gnome-user-share/apache-httpd into the Niri closure.
        nixpkgs.overlays = [
          (final: prev: {
            file-roller = (prev.file-roller.override { nautilus = null; }).overrideAttrs (old: {
              mesonFlags = (old.mesonFlags or [ ]) ++ [ "-Dnautilus-actions=disabled" ];
            });
            cliphist = prev.cliphist.overrideAttrs (_old: {
              postPatch = "";
              postInstall = "";
            });
            xwayland-satellite = final.symlinkJoin {
              name = "${prev.xwayland-satellite.name}-quiet";
              paths = [ prev.xwayland-satellite ];
              nativeBuildInputs = [ final.makeWrapper ];
              postBuild = ''
                rm "$out/bin/xwayland-satellite"
                makeWrapper "${prev.xwayland-satellite}/bin/xwayland-satellite" "$out/bin/xwayland-satellite" \
                  --set-default RUST_LOG warn
              '';
              meta = builtins.removeAttrs prev.xwayland-satellite.meta [ "outputsToInstall" ];
            };
            blueman = prev.blueman.overrideAttrs (old: {
              postPatch = (old.postPatch or "") + ''
                substituteInPlace blueman/main/indicators/StatusNotifierItem.py \
                  --replace-fail \
                    'lambda ids, props: [(idx, self._render_item(item)) for idx, item in self._iterate_items()' \
                    "lambda ids, props: ([(0, {'children-display': GLib.Variant('s', 'submenu')})] if 0 in ids else []) + [(idx, self._render_item(item)) for idx, item in self._iterate_items()"
              '';
            });
            swaylock = prev.swaylock.overrideAttrs (old: {
              postInstall = (old.postInstall or "") + ''
                export GDK_PIXBUF_MODULE_FILE="${
                  final.runCommand "swaylock-gdk-pixbuf-loaders.cache" { preferLocalBuild = true; } ''
                    (
                      for pkg in ${final.gdk-pixbuf} ${final.librsvg} ${final.webp-pixbuf-loader}; do
                        GDK_PIXBUF_MODULEDIR="$pkg/${final.gdk-pixbuf.moduleDir}" \
                          ${final.gdk-pixbuf.dev}/bin/gdk-pixbuf-query-loaders
                      done
                    ) > "$out"
                  ''
                }"
              '';
            });
          })
        ];

        programs.niri = {
          enable = true;
          # Disable Nautilus portal; FileChooser uses lxqt (libfm-qt) below, and Nemo is the file manager.
          useNautilus = false;
        };

        # Propagate Niri's Qt/Wayland theme env into systemd --user BEFORE graphical-session.target
        # starts XDG autostart apps (KeePassXC, KDE Connect, Equibop, D-Bus activations), which do
        # NOT inherit niri/config.kdl's `environment { ... }` block.
        systemd.user.services."niri" = {
          overrideStrategy = "asDropin";
          restartIfChanged = false;
          enableDefaultPath = false;
          serviceConfig = {
            ExecStartPre = [
              (pkgs.writeShellScript "niri-export-theme-env" ''
                export QT_QPA_PLATFORMTHEME=qt6ct
                export QT_QPA_PLATFORM="wayland;xcb"
                export NIXOS_OZONE_WL=1
                ${config.systemd.package}/bin/systemctl --user import-environment QT_QPA_PLATFORMTHEME QT_QPA_PLATFORM NIXOS_OZONE_WL
                ${pkgs.dbus}/bin/dbus-update-activation-environment --systemd QT_QPA_PLATFORMTHEME QT_QPA_PLATFORM NIXOS_OZONE_WL
              '')
            ];
            ExecStopPost = [
              "-${config.systemd.package}/bin/systemctl --user unset-environment QT_QPA_PLATFORMTHEME"
            ];
          };
        };

        # Keep GTK3 XDG autostart daemons supervised against unexpected exits.
        systemd.user.services."app-polkit\\x2dgnome\\x2dauthentication\\x2dagent\\x2d1@autostart" = {
          overrideStrategy = "asDropin";
          restartIfChanged = false;
          enableDefaultPath = false;
          serviceConfig = {
            Restart = "on-failure";
            RestartSec = 1;
          };
        };
        systemd.user.services."app-nm\\x2dapplet@autostart" = {
          overrideStrategy = "asDropin";
          restartIfChanged = false;
          enableDefaultPath = false;
          serviceConfig = {
            Restart = "on-failure";
            RestartSec = 1;
          };
        };
        systemd.user.services."app-blueman@autostart" = {
          overrideStrategy = "asDropin";
          restartIfChanged = false;
          enableDefaultPath = false;
          serviceConfig = {
            Restart = "on-failure";
            RestartSec = 1;
          };
        };

        # Upstream xdg-desktop-portal-lxqt.service hardcodes QT_QPA_PLATFORMTHEME=lxqt, which
        # defaults to a light Fusion palette outside LXQt. Force qt6ct so Fm::FileDialog
        # inherits Niri's lunar-dark palette and breeze-dark icons.
        systemd.user.services."xdg-desktop-portal-lxqt" = {
          overrideStrategy = "asDropin";
          enableDefaultPath = false;
          environment.QT_QPA_PLATFORMTHEME = "qt6ct";
        };

        # Phase 2 cutover: greetd + tuigreet launching Niri, with gnome-keyring
        # unlocked via PAM as the sole org.freedesktop.secrets provider.
        services.greetd = {
          enable = true;
          useTextGreeter = true;
          settings = {
            default_session = {
              command = "${pkgs.tuigreet}/bin/tuigreet --time --remember --cmd niri-session";
              user = "greeter";
            };
          };
        };
        services.gnome.gnome-keyring.enable = true;
        # Keep core's hardened OpenSSH agent (ADR 0013) instead of GNOME's gcr-ssh-agent
        services.gnome.gcr-ssh-agent.enable = false;
        security.pam.services.greetd.enableGnomeKeyring = true;
        security.pam.services.login.enableGnomeKeyring = true;
        security.pam.services.swaylock = { };
        xdg.portal = {
          extraPortals = [ pkgs.lxqt.xdg-desktop-portal-lxqt ];
          config.niri = {
            "org.freedesktop.impl.portal.FileChooser" = lib.mkForce "lxqt";
            "org.freedesktop.impl.portal.Secret" = "gnome-keyring";
          };
        };

        # Match powerdevil's AC/LidAction = 0 when docked on AC (e.g. external ultrawide).
        services.logind.settings.Login.HandleLidSwitchExternalPower = lib.mkDefault "ignore";

        # Trash, MTP, thumbnails, and removable mounts for Nemo + udiskie.
        services.gvfs.enable = true;
        services.udisks2.enable = true;
        services.blueman.enable = true;
        programs.dconf.enable = true;

        # Carry over regional formats previously managed via ~/.config/plasma-localerc.
        i18n.extraLocaleSettings = {
          LC_ADDRESS = lib.mkDefault "C";
          LC_MEASUREMENT = lib.mkDefault "th_TH.UTF-8";
          LC_MONETARY = lib.mkDefault "th_TH.UTF-8";
          LC_NAME = lib.mkDefault "th_TH.UTF-8";
          LC_NUMERIC = lib.mkDefault "th_TH.UTF-8";
          LC_PAPER = lib.mkDefault "th_TH.UTF-8";
          LC_TELEPHONE = lib.mkDefault "th_TH.UTF-8";
          LC_TIME = lib.mkDefault "C";
        };

        environment.systemPackages = with pkgs; [
          # Wayland session & composable shell plumbing
          xwayland-satellite
          waybar
          swaynotificationcenter
          libnotify
          wl-clipboard
          cliphist
          wtype
          grim
          slurp
          satty
          polkit_gnome
          swayidle
          swaylock
          swaybg
          udiskie
          wl-mirror
          niri-keydeck
          niri-display-osd
          niri-steam-hint
          niri-menus

          # Hardware / desktop tray & controls
          brightnessctl
          playerctl
          pavucontrol
          networkmanagerapplet
          blueman

          # Dark GTK & Qt6 theming + icons + cursor (breeze-dark for GTK4/Qt6)
          adw-gtk3
          bibata-cursors
          qt6Packages.qt6ct
          kdePackages.breeze-icons

          # Daily GUI applications (WM-friendly replacements)
          ghostty
          (nemo-with-extensions.override {
            extensions = [
              pkgs.nemo-fileroller
            ];
          })
          bulky
          file-roller
          _7zz
          unzip
          zip
          zstd
          gnome-text-editor
          gnome-calculator
          nomacs
        ];
      };
    };
}
