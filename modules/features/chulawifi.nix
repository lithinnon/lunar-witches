# Feature: Chulalongkorn University WiFi (ChulaWiFi & eduroam) 802.1x
# Thin trait over github:MiniHarinn/chula-flake — importing this module is the
# opt-in; the leaf manifest enables `chula.wifi.sops.enable` or supplies `chula.wifi.environmentFile`.
{ inputs, ... }:

{
  flake.nixosModules.feature-chulawifi =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = [ inputs.chula.nixosModules.wifi ];

      networking.networkmanager.enable = lib.mkDefault true;

      # Quirk 1: wpa_supplicant disables TLS 1.0 in phase 1 by default, but
      # Chula's RADIUS requires it (0x20 = tls-1-0-enable).
      networking.networkmanager.ensureProfiles.profiles = lib.mkIf config.chula.wifi.enable (
        lib.genAttrs [ "chula-wifi" "chula-eduroam" ] (_: {
          "802-1x".phase1-auth-flags = 32;
        })
      );

      # Quirk 2: NM keyfiles require backslashes in values to be escaped as
      # '\\'. Upstream ensureProfiles uses systemd's EnvironmentFile=, which
      # silently eats/collapses backslashes before envsubst can see them,
      # leaving 0 backslashes in the rendered profile. Post-substitute the
      # uncorrupted raw password directly from the SOPS RAM secret into the keyfile
      # with proper GKeyFile escaping ('\' -> '\\') so authentication succeeds on boot.
      systemd.services.NetworkManager-ensure-profiles = lib.mkIf config.chula.wifi.enable {
        script = lib.mkAfter ''
          ${pkgs.python3Minimal}/bin/python3 - <<'EOF'
          import os

          secret_file = ${
            if
              (
                config.chula.wifi ? sops
                && config.chula.wifi.sops.enable
                && (config.sops.secrets ? "chula-wifi/password")
              )
            then
              "\"${config.sops.secrets."chula-wifi/password".path}\""
            else
              "\"\""
          }

          if secret_file and os.path.exists(secret_file):
              with open(secret_file, "r", encoding="utf-8") as f:
                  pw = f.read().rstrip("\r\n")
              # In GLib GKeyFile format, backslashes must be escaped as \\
              escaped_pw = pw.replace("\\", "\\\\")
              for conn in ["chula-wifi", "chula-eduroam"]:
                  path = f"/run/NetworkManager/system-connections/{conn}.nmconnection"
                  if os.path.exists(path):
                      with open(path, "r", encoding="utf-8") as f:
                          lines = f.readlines()
                      with open(path, "w", encoding="utf-8") as f:
                          for line in lines:
                              if line.startswith("password="):
                                  f.write(f"password={escaped_pw}\n")
                              else:
                                  f.write(line)
                      os.chmod(path, 0o600)
          EOF
          ${config.networking.networkmanager.package}/bin/nmcli connection reload
        '';
      };
    };
}
