# Capability suite: Desktop Fonts & Typography (CJK support, Nerd Fonts)
{ ... }:

{
  flake.nixosModules.suite-desktop-fonts = { pkgs, ... }: {
    fonts.packages = with pkgs; [
      inter
      noto-fonts
      noto-fonts-cjk-sans
      noto-fonts-cjk-serif
      noto-fonts-color-emoji
      nerd-fonts.jetbrains-mono
      nerd-fonts.fira-code
      nerd-fonts.monaspace
    ];

    fonts.fontconfig = {
      defaultFonts = {
        serif = [
          "Noto Serif"
          "Noto Serif CJK JP"
          "Noto Serif CJK SC"
          "Noto Serif CJK KR"
          "Noto Serif Thai"
        ];
        sansSerif = [
          "Noto Sans"
          "Noto Sans CJK JP"
          "Noto Sans CJK SC"
          "Noto Sans CJK KR"
          "Noto Sans Thai"
        ];
        monospace = [
          "JetBrainsMono Nerd Font"
          "Noto Sans Mono CJK JP"
          "Noto Sans Thai"
        ];
        emoji = [ "Noto Color Emoji" ];
      };

      localConf = ''
        <?xml version="1.0"?>
        <!DOCTYPE fontconfig SYSTEM "urn:fontconfig:fonts.dtd">
        <fontconfig>
          <!-- Map deprecated Noto Sans Thai UI to Noto Sans Thai for system-ui fallback -->
          <match target="pattern">
            <test name="family">
              <string>Noto Sans Thai UI</string>
            </test>
            <edit name="family" mode="assign" binding="strong">
              <string>Noto Sans Thai</string>
            </edit>
          </match>

          <!-- Prevent legacy FreeSerif and Unifont from hijacking Thai and generic fallback -->
          <selectfont>
            <rejectfont>
              <glob>*FreeSerif*</glob>
              <glob>*unifont*</glob>
            </rejectfont>
          </selectfont>
        </fontconfig>
      '';
    };
  };
}
