# Capability suites aggregator
{ ... }:

{
  imports = [
    ./desktop/common.nix
    ./desktop/plasma.nix
    ./desktop/niri.nix
    ./desktop/audio.nix
    ./desktop/fonts.nix
    ./desktop/apps.nix
    ./desktop/service-deck.nix
    ./education/kafae.nix
    ./gaming/default.nix
    ./ai/rocm.nix
    ./ai/claude.nix
    ./ai/antigravity.nix
    ./ai/local.nix
    ./ai/loom.nix
    ./ai/comfyui.nix
    ./ai/prose.nix
    ./ai/open-webui.nix
    ./ai/skills.nix
    ./ai/pi.nix
    ./ai/deepseek-harness.nix
    ./development/default.nix
    ./development/gamedev.nix
  ];
}
