{
  writeShellApplication,
  coreutils,
  e2fsprogs,
  findutils,
  gawk,
  systemd,
  util-linux,
}:

writeShellApplication {
  name = "sd-release";

  runtimeInputs = [
    coreutils
    e2fsprogs
    findutils
    gawk
    systemd
    util-linux
  ];

  text = builtins.readFile ./sd-release.sh;

  meta = {
    description = "Release an SD card filesystem held after the card dropped out, then check and remount it";
    mainProgram = "sd-release";
  };
}
