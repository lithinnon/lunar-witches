# Niri session theming & desktop app integration: cursor, GTK/dconf, Qt6ct, nomacs, Nemo, Ghostty
{
  lib,
  pkgs,
  osConfig,
  ...
}:

let
  enabled = osConfig.programs.niri.enable or false;
  palette = import ./palette.nix;

  copyPathScript = pkgs.writeShellScriptBin "nemo-copy-path" ''
    set -euo pipefail
    printf '%s\n' "$@" | ${pkgs.wl-clipboard}/bin/wl-copy
  '';

  # Qt6ct dark palette matching Waybar/Fuzzel/Mako/Ghostty (#14161b / #1e222a / #84fad8).
  # Columns follow QPalette::ColorRole order (21 entries).
  lunarDarkQtColors = pkgs.writeText "lunar-dark.conf" ''
    [ColorScheme]
    active_colors=#ffe6ebf5, #ff1e222a, #ff353d4d, #ff262d3a, #ff101216, #ff2c3545, #ffe6ebf5, #ffffffff, #ffe6ebf5, #ff14161b, #ff181b22, #ff0d0f12, #ff84fad8, #ff14161b, #ff84fad8, #ff6bc8b0, #ff1b1f27, #ff14161b, #ff1e222a, #ffe6ebf5, #808b93a7
    disabled_colors=#ff6c7487, #ff1b1f27, #ff2c3545, #ff232833, #ff101216, #ff262d3a, #ff6c7487, #ff8b93a7, #ff6c7487, #ff14161b, #ff181b22, #ff0d0f12, #ff2c3545, #ff6c7487, #ff549c89, #ff457a6d, #ff1b1f27, #ff14161b, #ff1e222a, #ff8b93a7, #606c7487
    inactive_colors=#ffc5ccd9, #ff1e222a, #ff303746, #ff242a36, #ff101216, #ff29303f, #ffc5ccd9, #ffe6ebf5, #ffc5ccd9, #ff14161b, #ff181b22, #ff0d0f12, #ff2c3545, #ffe6ebf5, #ff84fad8, #ff6bc8b0, #ff1b1f27, #ff14161b, #ff1e222a, #ffe6ebf5, #808b93a7
  '';
in
lib.mkIf enabled {
  home.packages = [
    copyPathScript
  ];

  home.pointerCursor = {
    enable = true;
    package = pkgs.bibata-cursors;
    name = palette.cursorTheme;
    size = palette.cursorSize;
    gtk.enable = true;
    x11.enable = true;
  };

  # Ensure dark mode across GTK4/libadwaita (gnome-text-editor, gnome-calculator, file-roller)
  # and GTK3 apps (nemo via adw-gtk3).
  dconf.settings = {
    "org/gnome/desktop/interface" = {
      color-scheme = "prefer-dark";
      gtk-theme = "adw-gtk3-dark";
      icon-theme = "breeze-dark";
      cursor-theme = palette.cursorTheme;
      cursor-size = palette.cursorSize;
      font-name = "Noto Sans 10";
      monospace-font-name = "JetBrainsMono Nerd Font 10";
    };
    "org/nemo/preferences" = {
      default-folder-viewer = "list-view";
      show-hidden-files = false;
      show-full-path-titles = true;
      enable-delete = true;
      always-use-location-entry = false;
      date-format = "iso";
    };
    "org/nemo/list-view" = {
      default-visible-columns = [
        "name"
        "size"
        "type"
        "date_modified"
      ];
    };
    "org/nemo/preferences/menu-config" = {
      selection-menu-copy-to = true;
      selection-menu-move-to = true;
    };
    "org/gnome/TextEditor" = {
      restore-session = true;
      style-scheme = "Adwaita-dark";
      use-system-font = false;
      custom-font = "JetBrainsMono Nerd Font 11";
      show-line-numbers = true;
      highlight-current-line = true;
    };
  };

  # Enforce dark theme across all Qt6 apps (KeePassXC, nomacs, KDE Connect, etc.) in Niri.
  xdg.configFile."qt6ct/qt6ct.conf".text = ''
    [Appearance]
    color_scheme_path=${lunarDarkQtColors}
    custom_palette=true
    icon_theme=breeze-dark
    standard_dialogs=default
    style=Fusion

    [Fonts]
    fixed="JetBrainsMono Nerd Font,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
    general="Noto Sans,10,-1,5,400,0,0,0,0,0,0,0,0,0,0,1"
  '';

  # nomacs defaults to Light-Theme.css and hardcodes #f8f8f8 canvas/icon RGBA colors,
  # ignoring qt6ct's palette. Patch only [DisplaySettings] so window state stays writable.
  home.activation.nomacsDarkTheme = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    ${pkgs.python3}/bin/python3 ${../scripts/nomacs-dark-theme.py} \
      "${osConfig.users.users.nnon.home}/.config/nomacs/Image Lounge.conf"
  '';

  # Seed GTK3/Nemo sidebar bookmarks once if empty, keeping the file writable & persisted.
  home.activation.seedGtkBookmarks = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    bm="${osConfig.users.users.nnon.home}/.config/gtk-3.0/bookmarks"
    mkdir -p "$(dirname "$bm")"
    if [ ! -s "$bm" ]; then
      printf '%s\n' \
        "file://${osConfig.users.users.nnon.home}/Documents" \
        "file://${osConfig.users.users.nnon.home}/Downloads" \
        "file://${osConfig.users.users.nnon.home}/Pictures" \
        "file://${osConfig.users.users.nnon.home}/Videos" \
        "file://${osConfig.users.users.nnon.home}/Projects" \
        "file://${osConfig.users.users.nnon.home}/Sync" \
        > "$bm"
    fi
  '';

  # Nemo right-click "Copy Location" action
  xdg.dataFile."nemo/actions/copy-path.nemo_action".text = ''
    [Nemo Action]
    Active=true
    Name=Copy Location
    Comment=Copy selected path(s) to the clipboard
    Exec=${copyPathScript}/bin/nemo-copy-path %F
    Selection=notnone
    Extensions=any;
    Icon-Name=edit-copy
    Quote=double
  '';

  # Fast dark terminal with Kitty graphics protocol + Nerd/CJK/Thai fonts
  programs.ghostty = {
    enable = true;
    settings = {
      font-family = "JetBrainsMono Nerd Font";
      font-size = 11;
      theme = "Atom One Dark";
      background = palette.bgHex;
      foreground = palette.fgHex;
      cursor-color = palette.accentHex;
      selection-background = "#2c3545";
      selection-foreground = palette.fgHex;
      window-padding-x = 8;
      window-padding-y = 6;
      confirm-close-surface = false;
      gtk-titlebar = false;
      copy-on-select = "clipboard";
    };
  };
}
