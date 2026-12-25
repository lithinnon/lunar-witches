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
        nixpkgs.overlays = [
          (final: prev: {
            cliphist = prev.cliphist.overrideAttrs (_old: {
              postPatch = "";
              postInstall = "";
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
          # FileChooser portal uses gtk instead of pulling in Nautilus; Nemo is the file manager.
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

        # Recover GTK3 XDG autostart daemons if libxkbcommon/GDK3 aborts during early Niri startup.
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
        xdg.portal.config.niri."org.freedesktop.impl.portal.Secret" = "gnome-keyring";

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
