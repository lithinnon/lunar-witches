{
  writers,
  coreutils,
  procps,
}:

writers.writePython3Bin "browser-backup"
  {
    flakeIgnore = [
      "E"
      "W"
    ];
  }
  (
    builtins.replaceStrings [ "@CP@" "@PGREP@" ] [ "${coreutils}/bin/cp" "${procps}/bin/pgrep" ] (
      builtins.readFile ./browser-backup.py
    )
  )
