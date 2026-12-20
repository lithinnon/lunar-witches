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
        # Upstream swaylock wraps GDK_PIXBUF_MODULE_FILE to librsvg's cache only,
        # which lacks webp-pixbuf-loader. Match swaybg's postInstall pattern so
        # Plasma's .webp screen-locker background loads everywhere (system + HM).
        nixpkgs.overlays = [
          (final: prev: {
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
        # NOT inherit niri/config.kdl's `environment { ... }` block. Unset on logout so switching
        # back to Plasma in Phase 1 never inherits qt6ct.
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

        # Phase 1 side-by-side coexistence with Plasma 6:
        # keep Plasma as default SDDM session and keep kwallet as the sole Secret Service
        # until Phase 2 removes Plasma and enables gnome-keyring cleanly.
        services.displayManager.defaultSession = lib.mkIf config.services.desktopManager.plasma6.enable (
          lib.mkForce "plasma"
        );
        services.gnome.gnome-keyring.enable = lib.mkIf config.services.desktopManager.plasma6.enable (
          lib.mkForce false
        );
        xdg.portal.config.niri."org.freedesktop.impl.portal.Secret" =
          lib.mkIf config.services.desktopManager.plasma6.enable (lib.mkForce "kwallet");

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
          fuzzel
          mako
          libnotify
          wl-clipboard
          cliphist
          rofimoji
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
          service-deck-menu
          cliphist-menu
          quick-menu

          # Hardware / desktop tray & controls
          brightnessctl
          playerctl
          pavucontrol
          networkmanagerapplet
          blueman

          # Dark GTK & Qt6 theming
          adw-gtk3
          qt6Packages.qt6ct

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
