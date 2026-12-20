{
  writers,
}:

writers.writePython3Bin "service-deck-menu" {
  flakeIgnore = [
    "E"
    "W"
  ];
} (builtins.readFile ./service-deck-menu.py)
