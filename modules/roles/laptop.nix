# Form factor role: Laptop
{ self, ... }:

{
  flake.nixosModules.role-laptop =
    {
      lib,
      pkgs,
      ...
    }:
    {
      imports = [
        self.nixosModules.boot-systemd
      ];

      networking.networkmanager = {
        enable = true;
        wifi = {
          powersave = true;
          scanRandMacAddress = lib.mkDefault true;
          macAddress = lib.mkDefault "stable";
        };
        plugins = with pkgs; [
          networkmanager-openvpn
        ];
      };

      # Do not stop NetworkManager before activation; restart it atomically after activation finishes
      systemd.services.NetworkManager.stopIfChanged = false;

      services.power-profiles-daemon.enable = lib.mkDefault true;
      services.upower = {
        enable = lib.mkDefault true;
        usePercentageForPolicy = lib.mkDefault true;
        percentageLow = lib.mkDefault 20;
        percentageCritical = lib.mkDefault 10;
        percentageAction = lib.mkDefault 5;
        criticalPowerAction = lib.mkDefault "PowerOff";
      };
      powerManagement.powertop.enable = true;

      # powertop --auto-tune blindly enables USB autosuspend on every USB device,
      # including HID mice/keyboards (e.g. Keychron M6 3434:d064), eating first
      # clicks after 2s of idle. Restore power/control=on for USB HID boot-protocol
      # input devices immediately after powertop runs and on hotplug (zero polling).
      systemd.services.powertop.serviceConfig.ExecStartPost = [
        (pkgs.writeShellScript "powertop-keep-usb-hid-awake" ''
          for intf in /sys/bus/usb/devices/*:*; do
            [ -r "$intf/bInterfaceClass" ] && [ -r "$intf/bInterfaceSubClass" ] || continue
            read -r cls < "$intf/bInterfaceClass" 2>/dev/null || continue
            read -r sub < "$intf/bInterfaceSubClass" 2>/dev/null || continue
            [ "$cls" = "03" ] && [ "$sub" = "01" ] || continue
            ctrl="''${intf%:*}/power/control"
            [ -w "$ctrl" ] && echo "on" > "$ctrl" || true
          done
        '')
      ];

      services.udev.extraRules = ''
        ACTION=="add", SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_interface", ATTR{bInterfaceClass}=="03", ATTR{bInterfaceSubClass}=="01", TEST=="../power/control", ATTR{../power/control}="on"
      '';

      systemd.tmpfiles.rules = [
        "z /sys/firmware/acpi/platform_profile 0666 root root -"
      ];
    };
}
