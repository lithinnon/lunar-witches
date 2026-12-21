# Minimal declarative NixOS Rescue ISO for lunar-qualia (impermanence & Btrfs recovery)
# Build with: nix build .#nixosConfigurations.lunar-qualia-rescue.config.system.build.isoImage
{
  inputs,
  lib,
  pkgs,
  ...
}:

let
  rootDevice = "/dev/disk/by-partlabel/NIXOS";

  lunarQualiaMount = pkgs.writeShellApplication {
    name = "lunar-qualia-mount";
    runtimeInputs = with pkgs; [
      coreutils
      util-linux
    ];
    text = ''
      ROOT_DEVICE=${lib.escapeShellArg rootDevice}
    ''
    + builtins.readFile ./rescue/lunar-qualia-mount.sh;
  };

  unmountLunarQualia = pkgs.writeShellApplication {
    name = "unmount-lunar-qualia";
    runtimeInputs = with pkgs; [
      coreutils
      util-linux
    ];
    text = builtins.readFile ./rescue/unmount-lunar-qualia.sh;
  };

  recoverRoot = pkgs.writeShellApplication {
    name = "recover-root";
    runtimeInputs = with pkgs; [
      btrfs-progs
      coreutils
      findutils
      gnugrep
      util-linux
    ];
    text = ''
      ROOT_DEVICE=${lib.escapeShellArg rootDevice}
    ''
    + builtins.readFile ../../modules/features/scripts/recover-root.sh;
  };
in
{
  imports = [
    "${inputs.nixpkgs}/nixos/modules/installer/cd-dvd/installation-cd-minimal.nix"
  ];

  networking.hostName = "lunar-qualia-rescue";
  boot.supportedFilesystems = [ "btrfs" ];

  # Fast zstd squashfs + clear ISO label for Ventoy
  isoImage.squashfsCompression = "zstd -Xcompression-level 6";
  isoImage.volumeID = lib.mkForce "LUNAR_QUALIA_RESCUE";
  image.baseName = lib.mkForce "lunar-qualia-rescue";

  environment.systemPackages = with pkgs; [
    lunarQualiaMount
    unmountLunarQualia
    recoverRoot
    btrfs-progs
    gptfdisk
    nvme-cli
    parted
    rsync
    tmux
    vim
  ];

  environment.etc."lunar-qualia.md".source = ./rescue/lunar-qualia.md;
  users.motd = builtins.readFile ./rescue/motd.txt;
}
