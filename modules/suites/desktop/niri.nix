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
        programs.niri = {
          enable = true;
          # FileChooser portal uses gtk instead of pulling in Nautilus; Nemo is the file manager.
          useNautilus = false;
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
          service-deck-menu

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
