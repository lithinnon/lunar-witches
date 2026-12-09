# Hardware trait: Realtek rtw89 PCIe wireless chipset quirks
# Disables 802.11 LPS/powersave (which wedges RTL8852CE firmware: "firmware failed to ack for leaving ps mode")
# while keeping PCIe ASPM L1/L1ss enabled for SoC/link idle power savings.
{ ... }:

{
  flake.nixosModules.hw-network-realtek-rtw89 =
    { lib, ... }:
    {
      networking.networkmanager.wifi.powersave = lib.mkForce false;

      boot.extraModprobeConfig = ''
        options rtw89_core disable_ps_mode=y
      '';
    };
}
