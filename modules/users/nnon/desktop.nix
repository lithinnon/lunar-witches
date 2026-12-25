# User desktop integration: XDG user dirs, MIME apps, packages, Service Deck, Digital
{
  config,
  lib,
  pkgs,
  inputs,
  osConfig,
  ...
}:

{
  home.packages = [
    inputs.bullvpn.packages.${pkgs.stdenv.hostPlatform.system}.default
    pkgs.espresso
    pkgs.browser-backup
  ];

  xdg.userDirs = {
    enable = true;
    createDirectories = true;
    desktop = "$HOME/Desktop";
    documents = "$HOME/Documents";
    download = "$HOME/Downloads";
    music = null;
    pictures = "$HOME/Pictures";
    videos = "$HOME/Videos";
    templates = null;
    publicShare = null;
    extraConfig = {
      PROJECTS = "$HOME/Projects";
    };
  };

  xdg.mime.enable = true;

  # Cloud storage FUSE mounts; remotes and mount points are supplied by spirit-world
  programs.rclone.enable = true;

  # On-demand refresh for mounts running with poll-interval=0: remount to drop stale dir caches.
  # Pending vfs-cache uploads survive the restart and resume on remount.
  home.file."GoogleDrive/update.sh" = {
    executable = true;
    text = ''
      #!${pkgs.bash}/bin/bash
      set -euo pipefail
      echo "Refreshing rclone mounts..."
      ${pkgs.systemd}/bin/systemctl --user restart 'rclone-mount:*'
      ${pkgs.systemd}/bin/systemctl --user list-units 'rclone-mount:*' --no-legend --plain \
        | ${pkgs.gawk}/bin/awk '{ print "  " $3 " " $1 }'
    '';
  };

  home.activation.updateMimeDatabase = lib.hm.dag.entryAfter [ "writeBoundary" ] ''
    $DRY_RUN_CMD ${pkgs.shared-mime-info}/bin/update-mime-database $VERBOSE_ARG "''${XDG_DATA_HOME:-$HOME/.local/share}/mime"
  '';

  xdg.dataFile."mime/packages/digital.xml".text = ''
    <?xml version="1.0" encoding="UTF-8"?>
    <mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
      <mime-type type="application/x-digital">
        <comment>Digital Logic Circuit</comment>
        <icon name="digital"/>
        <glob pattern="*.dig" weight="80"/>
        <root-XML namespaceURI="" localName="circuit"/>
        <sub-class-of type="application/xml"/>
      </mime-type>
      <mime-type type="text/x-digital">
        <comment>Digital Logic Circuit</comment>
        <icon name="digital"/>
        <glob pattern="*.dig" weight="80"/>
        <root-XML namespaceURI="" localName="circuit"/>
        <sub-class-of type="application/xml"/>
      </mime-type>
      <mime-type type="application/x-digital-testcase">
        <comment>Digital Test Case</comment>
        <icon name="digital"/>
        <glob pattern="*.tru" weight="80"/>
        <sub-class-of type="text/plain"/>
      </mime-type>
    </mime-info>
  '';

  xdg.desktopEntries.digital = {
    name = "Digital";
    genericName = "Digital Logic Simulator";
    comment = "Easy-to-use digital logic designer and circuit simulator";
    exec = "digital %F";
    icon = "digital";
    terminal = false;
    type = "Application";
    categories = [
      "Education"
      "Electronics"
    ];
    mimeType = [
      "application/x-digital"
      "text/x-digital"
      "application/x-digital-testcase"
    ];
  };

  xdg.desktopEntries.google-calendar = {
    name = "Google Calendar";
    genericName = "Calendar";
    comment = "Open Google Calendar in default browser";
    exec = "xdg-open https://calendar.google.com";
    icon = "office-calendar";
    terminal = false;
    type = "Application";
    categories = [
      "Office"
      "Calendar"
    ];
  };

  xdg.configFile."mimeapps.list".force = true;

  xdg.mimeApps = {
    enable = true;
    associations.added = {
      "application/x-digital" = [ "digital.desktop" ];
      "text/x-digital" = [ "digital.desktop" ];
      "application/x-digital-testcase" = [ "digital.desktop" ];
    };
    defaultApplications =
      let
        assign = desktop: mimes: lib.genAttrs mimes (_: desktop);
      in
      {
        "inode/directory" = "nemo.desktop";
        "application/pdf" = "ai.storyteller.pdfcraft.desktop";
        "application/epub+zip" = "com.github.johnfactotum.Foliate.desktop";
        "application/x-digital" = "digital.desktop";
        "text/x-digital" = "digital.desktop";
        "application/x-digital-testcase" = "digital.desktop";
        "text/html" = "brave-browser.desktop";
        "x-scheme-handler/http" = "brave-browser.desktop";
        "x-scheme-handler/https" = "brave-browser.desktop";
        "x-scheme-handler/mailto" = "brave-browser.desktop";
        "x-scheme-handler/claude-cli" = "claude-code-url-handler.desktop";
        "x-scheme-handler/curseforge" = "org.prismlauncher.PrismLauncher.desktop";
        "x-scheme-handler/discord" = "equibop.desktop";
        "x-scheme-handler/lemonade" = "lemonade-app-handler.desktop";
        "x-scheme-handler/mongodb" = "mongodb-compass.desktop";
        "x-scheme-handler/mongodb+srv" = "mongodb-compass.desktop";
        "x-scheme-handler/ror2mm" = "r2modman.desktop";
        "x-scheme-handler/sgdb" = "com.steamgriddb.SGDBoop.desktop";
        "x-scheme-handler/tg" = "org.telegram.desktop.desktop";
        "x-scheme-handler/tonsite" = "org.telegram.desktop.desktop";
      }
      // assign "org.gnome.TextEditor.desktop" [
        "text/plain"
        "text/markdown"
      ]
      // assign "org.nomacs.ImageLounge.desktop" [
        "image/png"
        "image/jpeg"
        "image/gif"
        "image/webp"
        "image/avif"
        "image/bmp"
        "image/tiff"
        "image/svg+xml"
        "image/x-icon"
        "image/heif"
        "image/jxl"
      ]
      // assign "mpv.desktop" [
        "video/mp4"
        "video/webm"
        "video/x-matroska"
        "application/x-matroska"
        "video/quicktime"
        "video/avi"
        "audio/mpeg"
        "audio/flac"
        "audio/ogg"
        "audio/wav"
        "audio/x-wav"
        "audio/mp4"
        "audio/aac"
        "audio/opus"
        "audio/webm"
        "audio/x-vorbis+ogg"
      ]
      // assign "org.gnome.FileRoller.desktop" [
        "application/zip"
        "application/x-tar"
        "application/gzip"
        "application/x-gzip"
        "application/x-bzip2"
        "application/x-xz"
        "application/zstd"
        "application/x-compressed-tar"
        "application/x-bzip-compressed-tar"
        "application/x-xz-compressed-tar"
        "application/x-zstd-compressed-tar"
        "application/x-7z-compressed"
        "application/vnd.rar"
        "application/x-rar"
      ];
  };

  programs.plasma-service-deck = {
    enable = true;
    groups = [
      {
        id = "hardware";
        name = "Hardware";
        icon = "preferences-system-hardware";
        services = [
          {
            id = "asusd.service";
            name = "ASUS Control";
            scope = "system";
          }
        ];
      }
      {
        id = "network";
        name = "Network";
        icon = "network-workgroup";
        services = [
          {
            id = "app-org.kde.kdeconnect.daemon@autostart.service";
            display_id = "kdeconnect.service";
            name = "KDE Connect";
            scope = "user";
          }
          {
            id = "syncthing.service";
            name = "Syncthing File Sync";
            scope = "system";
            autostart = true;
          }
        ];
      }
      {
        id = "ai";
        name = "AI";
        icon = "applications-science";
        services = [
          {
            id = "antigravity-cli-daemon.service";
            name = "Antigravity Remote";
            scope = "user";
            autostart = true;
          }
          {
            id = "sillytavern.service";
            name = "SillyTavern";
            scope = "user";
            autostart = false;
          }
          {
            id = "llama-swap.service";
            name = "llama-swap";
            scope = "user";
            autostart = false;
          }
          {
            id = "open-webui.service";
            name = "Open WebUI";
            scope = "system";
            autostart = false;
          }
          {
            id = "deepseek-harness.service";
            name = "DeepSeek Harness";
            scope = "user";
            autostart = false;
          }
          {
            id = "comfyui.service";
            name = "ComfyUI";
            scope = "user";
            autostart = false;
          }
        ];
      }
      {
        id = "gaming";
        name = "Gaming";
        icon = "applications-games";
        services = [
          {
            id = "game-stream.service";
            name = "Game Stream";
            scope = "user";
            autostart = false;
          }
        ];
      }
    ];
  };

  home.file."CU".source = config.lib.file.mkOutOfStoreSymlink "/home/nnon/Projects/CU";

  programs.mpv.enable = true;

  programs.brave = {
    enable = true;
    package = null;
    nativeMessagingHosts = [
      pkgs.keepassxc
    ];
  };

  # Twice-weekly CoW + SQLite-consistent backups of Brave, Waterfox (Flatpak), and matching
  # KWallet/GNOME Keyring databases into ~/.local/share/browser-backups/ (8 retained, ~4 weeks).
  systemd.user.services."browser-backup" = {
    Unit = {
      Description = "Back up browser logins, storage, and keyring databases";
    };
    Service = {
      Type = "oneshot";
      ExecStart = "${pkgs.browser-backup}/bin/browser-backup backup --keep 8";
    };
  };

  systemd.user.timers."browser-backup" = {
    Unit = {
      Description = "Twice-weekly browser login/storage/keyring backup";
    };
    Timer = {
      OnCalendar = "Mon,Thu 00:00:00";
      Persistent = true;
      RandomizedDelaySec = "15m";
    };
    Install = {
      WantedBy = [ "timers.target" ];
    };
  };

  home.file.".digital.cfg".text = ''
    <?xml version="1.0" encoding="utf-8"?>
    <attributes>
      <entry>
        <string>showTutorial</string>
        <boolean>false</boolean>
      </entry>
      <entry>
        <string>colorScheme</string>
        <de.neemann.digital.draw.graphics.ColorScheme_-ColorSchemes>DARK</de.neemann.digital.draw.graphics.ColorScheme_-ColorSchemes>
      </entry>
      <entry>
        <string>wireToolTips</string>
        <boolean>true</boolean>
      </entry>
    </attributes>
  '';
}
