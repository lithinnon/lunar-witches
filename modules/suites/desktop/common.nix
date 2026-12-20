# Shared desktop foundation: audio, fonts, Service Deck helper, conduct askpass, Wayland env
{ self, inputs, ... }:

{
  flake.nixosModules.suite-desktop-common =
    { lib, ... }:
    {
      key = "lunar-witches.suite-desktop-common";
      imports = [
        self.nixosModules.suite-desktop-audio
        self.nixosModules.suite-desktop-fonts
        self.nixosModules.suite-desktop-service-deck
        inputs.conduct.nixosModules.default
      ];

      programs.conduct = {
        enable = lib.mkDefault true;
        enableSudoAskpass = lib.mkDefault true;
        enableSshAskpass = lib.mkDefault true;
      };

      environment.sessionVariables = {
        NH_SUDO_ASKPASS = lib.mkDefault "/run/current-system/sw/bin/conduct";
        SSH_ASKPASS_REQUIRE = lib.mkDefault "prefer";
        NIXOS_OZONE_WL = lib.mkDefault "1";

        # Client-side Computer Use Agent (CUA) automation driver Wayland protocol backend
        CUA_DRIVER_RS_ENABLE_WAYLAND = lib.mkDefault "1";
      };
    };
}
