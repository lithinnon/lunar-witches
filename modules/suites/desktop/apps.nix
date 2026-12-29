# Capability suite: Daily Desktop Utilities & Native Applications
{ inputs, ... }:

{
  flake.nixosModules.suite-desktop-apps =
    {
      config,
      options,
      pkgs,
      ...
    }:
    let
      # Binary-cached Blender with Cycles HIP support retargeted from nixpkgs'
      # clr to the host's TheRock runtime (zero source build, zero nixpkgs ROCm
      # in the system closure).
      blenderPkg =
        if (options ? therock && config.therock.enable) then
          let
            blenderRocm = pkgs.blender.override { rocmSupport = true; };
            # Keep the path short enough to fit in hipew.c's compiled-in
            # "/nix/store/<32>-clr-<ver>/lib/libamdhip64.so" .rodata slot, and
            # avoid a lib/libamdhip64.so layout so therock's rocm_scan.py traces
            # directly to allowed rock.runtime.
            blenderHipShim = pkgs.runCommand "tr-hip" { } ''
              ln -s "${config.therock.rock.runtime}/lib" "$out"
            '';
          in
          pkgs.runCommand "blender-${blenderRocm.version}"
            {
              nativeBuildInputs = [ pkgs.python3 ];
              passthru = (blenderRocm.passthru or { }) // {
                unrelinked = blenderRocm;
              };
              meta = blenderRocm.meta;
            }
            ''
              cp -a --no-preserve=ownership "${blenderRocm}/." "$out"
              chmod -R u+w "$out"

              python3 - "${blenderRocm}" "$out" "${blenderHipShim}/libamdhip64.so" <<'PY'
              import os, re, sys

              old_out, new_out, hip_so = sys.argv[1:4]
              old_hash = os.path.basename(old_out)[:32].encode()
              new_hash = os.path.basename(new_out)[:32].encode()
              assert len(old_hash) == 32 and len(new_hash) == 32

              def replace_cstr(buf: bytes, pattern: bytes, replacement: bytes) -> bytes:
                  matches = list(re.finditer(pattern, buf))
                  assert matches, f"pattern not found: {pattern!r}"
                  out = bytearray(buf)
                  for m in matches:
                      span_len = m.end() - m.start()
                      assert len(replacement) <= span_len, (
                          f"replacement {replacement!r} ({len(replacement)}B) exceeds "
                          f"slot {m.group(0)!r} ({span_len}B)"
                      )
                      out[m.start():m.end()] = replacement + b"\x00" * (span_len - len(replacement))
                  return bytes(out)

              bin_path = os.path.join(new_out, "bin", ".blender-wrapped")
              data = open(bin_path, "rb").read()
              data = replace_cstr(
                  data,
                  rb"/nix/store/[0-9a-z]{32}-clr-[^/\x00]+/lib/libamdhip64\.so",
                  hip_so.encode(),
              )
              data = replace_cstr(
                  data,
                  rb"/nix/store/[0-9a-z]{32}-clr-[^/\x00]+/bin",
                  b"/nonexistent",
              )
              data = data.replace(old_hash, new_hash)
              mode = os.stat(bin_path).st_mode
              open(bin_path, "wb").write(data)
              os.chmod(bin_path, mode)

              wrap_path = os.path.join(new_out, "bin", "blender")
              wdata = open(wrap_path, "rb").read().replace(old_out.encode(), new_out.encode())
              wmode = os.stat(wrap_path).st_mode
              open(wrap_path, "wb").write(wdata)
              os.chmod(wrap_path, wmode)

              # Verify zero stray references to nixpkgs clr or the unrelinked blender.
              clr_re = re.compile(rb"/nix/store/[0-9a-z]{32}-clr-")
              for dp, _, fs in os.walk(new_out):
                  for name in fs:
                      p = os.path.join(dp, name)
                      if os.path.islink(p):
                          blob = os.readlink(p).encode()
                      elif os.path.isfile(p):
                          blob = open(p, "rb").read()
                      else:
                          continue
                      assert old_hash not in blob, f"stray unrelinked blender ref in {p}"
                      assert not clr_re.search(blob), f"stray clr ref in {p}"
              PY
            ''
        else
          pkgs.blender;

      # Offload Chromium/Electron disposable caches onto the per-user tmpfs
      # ($XDG_RUNTIME_DIR, /run/user/<uid>) to cut continuous Btrfs CoW SSD churn
      # without rebuilding Brave or Equibop from source.
      # Also disable OzoneBubblesUsePlatformWidgets on Wayland (preserving Nixpkgs'
      # existing --disable-features entries, since Chromium only honors the last
      # --disable-features flag) so bubbles/popups render on the main surface and
      # cannot leave pointer/grab focus stuck under Niri.
      braveWithTmpfsCache = pkgs.symlinkJoin {
        name = "${pkgs.brave.name}-tmpfs-cache";
        paths = [ pkgs.brave ];
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postBuild = ''
          rm "$out/bin/brave"
          makeWrapper "${pkgs.brave}/bin/brave" "$out/bin/brave" \
            --run 'mkdir -p "''${XDG_RUNTIME_DIR:-/tmp}/brave-cache"' \
            --add-flags '--disk-cache-dir=''${XDG_RUNTIME_DIR:-/tmp}/brave-cache --disk-cache-size=536870912 --media-cache-size=134217728 --disable-features=OutdatedBuildDetector,UseChromeOSDirectVideoDecoder,OzoneBubblesUsePlatformWidgets'

          if [ -d "$out/share/applications" ]; then
            for f in "$out/share/applications"/*.desktop; do
              [ -L "$f" ] || continue
              cp --remove-destination "$(readlink -f "$f")" "$f"
              substituteInPlace "$f" \
                --replace-quiet "${pkgs.brave}/bin/brave" "$out/bin/brave"
            done
          fi
        '';
        meta = builtins.removeAttrs pkgs.brave.meta [ "outputsToInstall" ];
      };

      equibopWithTmpfsCache = pkgs.symlinkJoin {
        name = "${pkgs.equibop.name}-tmpfs-cache";
        paths = [ pkgs.equibop ];
        nativeBuildInputs = [ pkgs.makeWrapper ];
        postBuild = ''
          rm "$out/bin/equibop"
          makeWrapper "${pkgs.equibop}/bin/equibop" "$out/bin/equibop" \
            --run '
              _eq_rt="''${XDG_RUNTIME_DIR:-/tmp}"
              _eq_cfg="''${XDG_CONFIG_HOME:-$HOME/.config}/equibop"
              mkdir -p "$_eq_rt/equibop-cache" "$_eq_rt/equibop-code-cache" "$_eq_cfg/sessionData"
              # Electron ignores --disk-cache-dir for Code Cache (and sometimes sessionData/Cache);
              # redirect both to tmpfs whenever no existing Equibop instance holds SingletonLock.
              if [ ! -e "$_eq_cfg/SingletonLock" ]; then
                for _pair in "Cache:equibop-cache" "Code Cache:equibop-code-cache"; do
                  _name="''${_pair%%:*}"
                  _dst="$_eq_rt/''${_pair#*:}"
                  _src="$_eq_cfg/sessionData/$_name"
                  if [ ! -L "$_src" ] || [ "$(readlink "$_src")" != "$_dst" ]; then
                    rm -rf "$_src"
                    ln -s "$_dst" "$_src"
                  fi
                done
              fi
            ' \
            --add-flags '--disk-cache-dir=''${XDG_RUNTIME_DIR:-/tmp}/equibop-cache --disk-cache-size=268435456'

          if [ -d "$out/share/applications" ]; then
            for f in "$out/share/applications"/*.desktop; do
              [ -L "$f" ] || continue
              cp --remove-destination "$(readlink -f "$f")" "$f"
              substituteInPlace "$f" \
                --replace-quiet "${pkgs.equibop}/bin/equibop" "$out/bin/equibop"
            done
          fi
        '';
        meta = builtins.removeAttrs pkgs.equibop.meta [ "outputsToInstall" ];
      };

      # Confine double-clicked AppImages in a bubblewrap sandbox: ephemeral tmpfs
      # $HOME, R/W ~/Downloads, R/O clicked AppImage, Wayland/X11/audio/GPU only
      # (no host D-Bus session bus, no ~/.ssh, ~/.gnupg, /persist, or browser data).
      appimageRunSandboxed = pkgs.writeShellApplication {
        name = "appimage-run-sandboxed";
        runtimeInputs = [
          pkgs.bubblewrap
          pkgs.appimage-run
          pkgs.coreutils
        ];
        text = ''
          if [ "$#" -lt 1 ]; then
            echo "Usage: appimage-run-sandboxed <AppImage> [args...]" >&2
            exit 1
          fi

          target="$(realpath -- "$1")"
          shift

          if [ ! -f "$target" ]; then
            echo "appimage-run-sandboxed: not a file: $target" >&2
            exit 1
          fi

          rt="''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}"
          base="$(basename -- "$target")"
          mount_target="/run/appimage/$base"

          bwrap_args=(
            --unshare-pid
            --unshare-uts
            --die-with-parent
            --new-session
            --ro-bind /nix /nix
            --ro-bind /etc /etc
            --dev /dev
            --dev-bind-try /dev/dri /dev/dri
            --dev-bind-try /dev/shm /dev/shm
            --proc /proc
            --tmpfs /tmp
            --tmpfs /run
            --ro-bind-try /run/current-system /run/current-system
            --ro-bind-try /run/opengl-driver /run/opengl-driver
            --ro-bind-try /run/opengl-driver-32 /run/opengl-driver-32
            --dir /run/appimage
            --ro-bind "$target" "$mount_target"
            --dir "$rt"
            --tmpfs /home
            --dir "$HOME"
            --bind-try "$HOME/Downloads" "$HOME/Downloads"
            --chdir "$HOME"
            --setenv XDG_RUNTIME_DIR "$rt"
          )

          if [ -n "''${WAYLAND_DISPLAY:-}" ] && [ -S "$rt/$WAYLAND_DISPLAY" ]; then
            bwrap_args+=(--ro-bind "$rt/$WAYLAND_DISPLAY" "$rt/$WAYLAND_DISPLAY")
          fi

          if [ -S "$rt/pipewire-0" ]; then
            bwrap_args+=(--ro-bind "$rt/pipewire-0" "$rt/pipewire-0")
          fi

          if [ -d "$rt/pulse" ]; then
            bwrap_args+=(--ro-bind "$rt/pulse" "$rt/pulse")
          fi

          if [ -n "''${DISPLAY:-}" ] && [[ "$DISPLAY" == *:* ]]; then
            display_nr="''${DISPLAY#*:}"
            display_nr="''${display_nr%%.*}"
            if [ -S "/tmp/.X11-unix/X$display_nr" ]; then
              bwrap_args+=(--dir /tmp/.X11-unix --ro-bind "/tmp/.X11-unix/X$display_nr" "/tmp/.X11-unix/X$display_nr")
            fi
          fi

          exec bwrap "''${bwrap_args[@]}" -- appimage-run "$mount_target" "$@"
        '';
      };
    in
    {
      imports = [
        inputs.nix-craftapps.nixosModules.default
        inputs.nix-flatpak.nixosModules.nix-flatpak
      ];

      programs.craftapps = {
        enable = true;
        apps.photocraft.enable = true;
        apps.filmcraft.enable = true;
        apps.pdfcraft.enable = true;
      };

      services.flatpak = {
        enable = true;
        uninstallUnmanaged = true;
        update.auto.enable = true;

        remotes = [
          {
            name = "flathub";
            location = "https://dl.flathub.org/repo/flathub.flatpakrepo";
          }
        ];

        packages = [
          {
            appId = "net.waterfox.waterfox";
            origin = "flathub";
          }
        ];

        # Expose /nix/store and the X11 font dir so host font symlinks resolve
        # inside Flatpak sandboxes (nix-craftapps' linkFonts populates
        # /usr/share/fonts/system -> /run/current-system/sw/share/X11/fonts,
        # which Flatpak bind-mounts at /run/host/fonts instead of its NixOS
        # fallback branch).
        overrides.settings = {
          global.Context.filesystems = [
            "/nix/store:ro"
            "/run/current-system/sw/share/X11/fonts:ro"
          ];
        };
      };

      programs.brave = {
        enable = true;
        package = braveWithTmpfsCache;
        policies = {
          BraveRewardsDisabled = true;
          BraveWalletDisabled = true;
          BraveVPNDisabled = true;
          BraveNewsDisabled = true;
          BraveAIChatEnabled = true;
          TorDisabled = false;
        };
      };

      programs.localsend = {
        enable = true;
        openFirewall = true;
      };

      programs.kdeconnect.enable = true;
      programs.gpu-screen-recorder.enable = true;

      environment.systemPackages = with pkgs; [
        gpu-screen-recorder-gtk
        yt-dlp
        qbittorrent
        btop
        # Headless build sandbox lacks fontmanager libraries, failing SVG/GUI font tests
        (digital.overrideAttrs (old: {
          buildPhase = builtins.replaceStrings [ "mvn package" ] [ "mvn package -DskipTests" ] old.buildPhase;
        }))
        (pkgs.runCommand "digital-mime" { } ''
          install -Dm644 ${pkgs.writeText "digital.xml" ''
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
          ''} $out/share/mime/packages/digital.xml

          install -Dm644 ${pkgs.writeText "digital.desktop" ''
            [Desktop Entry]
            Categories=Education;Electronics;
            Comment=Easy-to-use digital logic designer and circuit simulator
            Exec=digital %F
            Icon=digital
            Keywords=simulator;digital;circuits;
            MimeType=application/x-digital;text/x-digital;application/x-digital-testcase;
            Name=Digital
            Terminal=false
            Type=Application
            Version=1.5
          ''} $out/share/applications/digital.desktop
        '')
        # Digital++ — digital-egro
        (
          let
            digitalEgroPkg =
              inputs.digital-egro.packages.${pkgs.stdenv.hostPlatform.system}.default.overrideMavenAttrs
                (_: {
                  doCheck = false;
                  mvnHash = "sha256-cWm1gdIwc7HSZqvXBUbrdicN9JZusppRdGjr2PptgLQ=";
                });
          in
          pkgs.runCommand "digital-egro" { } ''
            mkdir -p $out/bin $out/share/applications $out/share
            ln -s ${digitalEgroPkg}/bin/digital $out/bin/digital-egro
            ln -s ${digitalEgroPkg}/bin/digital $out/bin/digital++
            cp -r ${digitalEgroPkg}/share/icons $out/share/ 2>/dev/null || true
            install -Dm644 ${pkgs.writeText "digital-egro.desktop" ''
              [Desktop Entry]
              Categories=Education;Electronics;
              Comment=Digital logic circuits (digital-egro)
              Exec=digital-egro %F
              Icon=digital
              Keywords=digital;egro;circuit;
              MimeType=application/x-digital;text/x-digital;application/x-digital-testcase;
              Name=Digital++
              Terminal=false
              Type=Application
              Version=1.5
            ''} $out/share/applications/digital-egro.desktop
          ''
        )
        # AppImage double-click support: shared-mime-info has no AppImage type,
        # so register *.AppImage by glob (weight 90 beats the generic ELF magic)
        # and ship a handler desktop entry — the one bundled with appimage-run
        # declares no %F, so it cannot receive the clicked file.
        (pkgs.runCommand "appimage-mime" { } ''
          install -Dm644 ${pkgs.writeText "appimage.xml" ''
            <?xml version="1.0" encoding="UTF-8"?>
            <mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
              <mime-type type="application/vnd.appimage">
                <comment>AppImage application</comment>
                <glob pattern="*.AppImage" weight="90"/>
                <glob pattern="*.appimage" weight="90"/>
              </mime-type>
            </mime-info>
          ''} $out/share/mime/packages/appimage.xml

          install -Dm644 ${pkgs.writeText "appimage-handler.desktop" ''
            [Desktop Entry]
            Categories=Utility;
            Comment=Run an AppImage in a bubblewrap sandbox
            Exec=appimage-run-sandboxed %F
            Icon=application-x-executable
            MimeType=application/vnd.appimage;
            Name=AppImage (Sandboxed)
            Terminal=false
            Type=Application
            Version=1.5
          ''} $out/share/applications/appimage-handler.desktop
        '')
        keepassxc
        telegram-desktop
        zoom-us
        equibopWithTmpfsCache
        yubioath-flutter
        obsidian
        upscayl
        blockbench
        blenderPkg
        (bottles.override {
          removeWarningPopup = true;
          extraPkgs = pkgs: [ pkgs.vulkan-tools ];
        })
        vulkan-tools
        unrar
        # Plain runner — deliberately no extra FHS packages (no webkit chain):
        # only AppImages whose libs the base env provides will run.
        appimage-run
        appimageRunSandboxed
        foliate
        poppler-utils
        tandem
      ];

      xdg.mime = {
        enable = true;
        defaultApplications = {
          "application/x-digital" = "digital.desktop";
          "text/x-digital" = "digital.desktop";
          "application/vnd.appimage" = "appimage-handler.desktop";
          "application/epub+zip" = "com.github.johnfactotum.Foliate.desktop";
        };
        addedAssociations = {
          "application/x-digital" = "digital.desktop";
          "text/x-digital" = "digital.desktop";
          "application/vnd.appimage" = "appimage-handler.desktop";
          "application/epub+zip" = "com.github.johnfactotum.Foliate.desktop";
        };
      };

      home-manager.sharedModules = [
        {
          xdg.configFile."autostart/equibop.desktop" = {
            force = true;
            text = ''
              [Desktop Entry]
              Type=Application
              Name=Equibop
              Comment=Equibop autostart script
              Exec=equibop --start-minimized
              StartupNotify=false
              Terminal=false
              Icon=equibop
            '';
          };

          xdg.configFile."equibop/detectable_fixes.json" = {
            force = true;
            text = builtins.toJSON [
              {
                id = "1440138512451244063";
                name = "Stella Sora";
                executables = [
                  {
                    name = "stellasora.exe";
                    is_launcher = false;
                    os = "win32";
                  }
                  {
                    name = "StellaSora.exe";
                    is_launcher = false;
                    os = "win32";
                  }
                ];
              }
            ];
          };
        }
      ];
    };
}
