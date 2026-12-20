{
  writers,
}:

writers.writePython3Bin "quick-menu" {
  flakeIgnore = [
    "E"
    "W"
  ];
} (builtins.readFile ./quick-menu.py)
