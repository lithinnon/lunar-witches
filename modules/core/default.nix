# Dendritic Core System Foundation (Universal for servers, laptops, desktops)
{ ... }:

{
  flake.nixosModules.core =
    {
      config,
      pkgs,
      lib,
      options,
      ...
    }:
    {
      options.core = {
        flakePath = lib.mkOption {
          type = lib.types.str;
          default = "/home/nnon/lunar-witches";
          description = "Path to the system flake repository for nh.";
        };
        timeZone = lib.mkOption {
          type = lib.types.str;
          default = "Asia/Bangkok";
          description = "System timezone.";
        };
        defaultLocale = lib.mkOption {
          type = lib.types.str;
          default = "en_US.UTF-8";
          description = "Default system locale.";
        };
      };

      config = {
        nix = {
          settings = {
            use-xdg-base-directories = true;
            experimental-features = [
              "nix-command"
              "flakes"
            ];
            auto-optimise-store = true;
            keep-outputs = true;
            keep-derivations = true;
            trusted-users = [
              "root"
            ];
            substituters = [
              "https://cache.nixos.org"
              "https://nix-community.cachix.org"
              "https://nyx-cache.chaotic.cx"
              "https://ezkea.cachix.org"
              "https://wvhulle.cachix.org"
            ];
            trusted-public-keys = [
              "cache.nixos.org-1:6NCHdD59X431o0gWypbMrAURkbJ16ZPMQFGspcDShjY="
              "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
              "nyx-cache.chaotic.cx:dJxTrgMC3V3cFfyIiBQDQorG6k1LsqurH/srpMSq7qk="
              "ezkea.cachix.org-1:ioBmUbJTZIKsHmWWXPe1FSFbeVe+afhfgqgTSNd34eI="
              "wvhulle.cachix.org-1:heXx8DZMiRsKUx6l1TxNoF+Nmtmz66QEdsonQzc1ir0="
            ];
          };
        };

        programs.nh = {
          enable = true;
          clean = {
            enable = true;
            dates = "*-*-1/3 00:00:00";
            extraArgs = "--keep-since 1d --keep 10";
          };
          flake = config.core.flakePath;
        };

        # Reduce SSD write wear: mount /tmp on a bounded tmpfs while keeping large
        # Nix build trees on disk (/var/tmp, compressed Btrfs) so big builds never
        # ENOSPC or starve unified RAM when GPU/TTM workloads are active.
        boot.tmp = {
          useTmpfs = lib.mkDefault true;
          tmpfsSize = lib.mkDefault "4G";
        };
        systemd.services.nix-daemon.environment.TMPDIR = lib.mkDefault "/var/tmp";

        # Bound persistent journal and coredump disk/write footprints.
        services.journald.settings.Journal = {
          SystemMaxUse = lib.mkDefault "500M";
          RuntimeMaxUse = lib.mkDefault "128M";
        };
        systemd.coredump.settings.Coredump = {
          ProcessSizeMax = lib.mkDefault "256M";
          ExternalSizeMax = lib.mkDefault "256M";
          MaxUse = lib.mkDefault "256M";
        };

        programs.fish.enable = true;
        programs.ssh.startAgent = true;

        users.users.root.hashedPasswordFile = lib.mkIf (
          options ? sops && config.sops.secrets ? "root_password_hash"
        ) config.sops.secrets."root_password_hash".path;

        # Native nftables firewall backend (matches bullvpn kill-switch and Tailscale)
        networking.nftables.enable = lib.mkDefault true;

        # Local stub resolver with opportunistic DNS-over-TLS (preserves Tailscale split-DNS
        # and campus/LAN internal resolvers while encrypting upstream queries when supported).
        services.resolved = {
          enable = lib.mkDefault true;
          settings.Resolve = {
            DNSOverTLS = lib.mkDefault "opportunistic";
            LLMNR = lib.mkDefault "false";
          };
        };

        # Baseline kernel hardening compatible with CachyOS Zen 4, ROCm, KVM, and gaming.
        boot.kernel.sysctl = {
          # Block cross-process ptrace (KeePassXC, browsers, ssh-agent) while keeping gdb on children
          "kernel.yama.ptrace_scope" = lib.mkDefault 1;
          "kernel.kptr_restrict" = lib.mkOverride 900 2;
          "kernel.dmesg_restrict" = lib.mkDefault 1;
          "kernel.unprivileged_bpf_disabled" = lib.mkDefault 1;
          "net.core.bpf_jit_harden" = lib.mkDefault 2;
          "fs.suid_dumpable" = lib.mkDefault 0;
          "fs.protected_fifos" = lib.mkDefault 2;
          "fs.protected_regular" = lib.mkDefault 2;
          "net.ipv4.conf.all.accept_redirects" = lib.mkDefault 0;
          "net.ipv4.conf.default.accept_redirects" = lib.mkDefault 0;
          "net.ipv6.conf.all.accept_redirects" = lib.mkDefault 0;
          "net.ipv6.conf.default.accept_redirects" = lib.mkDefault 0;
          "net.ipv4.conf.all.send_redirects" = lib.mkDefault 0;
          "net.ipv4.conf.default.send_redirects" = lib.mkDefault 0;
          "net.ipv4.tcp_syncookies" = lib.mkDefault 1;
          "net.ipv4.tcp_rfc1337" = lib.mkDefault 1;
        };

        # Graphical AskPass passthrough for conduct
        security.sudo.extraConfig = ''
          Defaults passprompt_override,env_keep+="SUDO_ASKPASS"
        '';

        # Unlimited locked memory for hardware accelerators (NPU DMA, ROCm, io_uring, audio)
        security.pam.loginLimits = [
          {
            domain = "*";
            item = "memlock";
            type = "-";
            value = "unlimited";
          }
        ];
        systemd.settings.Manager.DefaultLimitMEMLOCK = "infinity";
        systemd.user.settings.Manager.DefaultLimitMEMLOCK = "infinity";

        time.timeZone = config.core.timeZone;
        i18n.defaultLocale = config.core.defaultLocale;

        environment.systemPackages = with pkgs; [
          curl
          wget
          git
          neovim
          fastfetch
          pciutils
          usbutils
          nftables
          wireguard-tools
          openvpn
          # Upstream nixpkgs bug: python3.14-doc runs sphinx-build from tarball root with
          # sphinxRoot = "Doc", breaking Doc/conf.py's relative tools/static/search_scorer.js
          # under Sphinx 9.2. Override .doc on the systemPackages entry only (no python3 rebuild).
          (
            python3
            // {
              doc = python3.doc.overrideAttrs {
                postUnpack = ''
                  sourceRoot="$sourceRoot/Doc"
                '';
                dontInstall = true;
                sphinxRoot = ".";
              };
            }
          )
          btrfs-progs
          zip
          unzip
        ];

        system.stateVersion = "26.05";
      };
    };
}
