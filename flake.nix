{
  description = "Essence of the Lunar Witches, their Spirit World, where the sisters resides.";

  inputs = {
    self.submodules = true;
    nixpkgs.url = "github:nixos/nixpkgs/nixos-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    chaotic = {
      url = "github:chaotic-cx/nyx/nyxpkgs-unstable";
      inputs.home-manager.follows = "home-manager";
    };

    antigravity-flake = {
      url = "github:Hy4ri/antigravity-flake";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    aagl = {
      url = "github:ezKEa/aagl-gtk-on-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    bullvpn = {
      url = "path:/home/nnon/Projects/github.com/lithinnon/bullvpn";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    conduct = {
      url = "github:lithinnon/conduct";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    # One shared AMD TheRock ROCm (system, dev shells, uv/uv2nix projects).
    # Not following our nixpkgs on purpose: its own pin gives the same store
    # paths as projects on the same therock-nixos revision.
    therock.url = "github:lithinnon/therock-nixos";

    loom-nixos = {
      url = "github:lithinnon/loom-nixos";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    bedrock-on-linux = {
      url = "github:Wyze3306/BedrockOnLinux";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    chula = {
      url = "github:MiniHarinn/chula-flake";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    digital-egro = {
      url = "github:MiniHarinn/digital-egro";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nix-craftapps = {
      url = "github:olafkfreund/nix-craftapps";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    kafae = {
      url = "github:MiniHarinn/kafae";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    bootvine = {
      url = "git+https://codeberg.org/wvhulle/bootvine";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    hytale-launcher = {
      url = "github:JPyke3/hytale-launcher-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    nix-flatpak.url = "github:gmodena/nix-flatpak";

    nix-vscode-extensions = {
      url = "github:nix-community/nix-vscode-extensions";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    mattpocock-skills = {
      url = "github:mattpocock/skills";
      flake = false;
    };

    loom-skills = {
      url = "github:loom-fun/loom-skills";
      flake = false;
    };

    disko = {
      url = "github:nix-community/disko";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    impermanence = {
      url = "github:nix-community/impermanence";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "home-manager";
      };
    };

    plasma-manager = {
      url = "github:nix-community/plasma-manager";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        home-manager.follows = "home-manager";
      };
    };

    sops-nix = {
      url = "github:Mic92/sops-nix";
      inputs.nixpkgs.follows = "nixpkgs";
    };

    claude-desktop = {
      url = "github:aaddrick/claude-desktop-debian";
      inputs = {
        nixpkgs.follows = "nixpkgs";
        flake-parts.follows = "flake-parts";
      };
    };

    # Libraries / Dependencies
    flake-parts = {
      url = "github:hercules-ci/flake-parts";
      inputs.nixpkgs-lib.follows = "nixpkgs";
    };
  };

  outputs =
    inputs@{ flake-parts, ... }:
    flake-parts.lib.mkFlake { inherit inputs; } {
      systems = [ "x86_64-linux" ];

      imports = [
        ./modules
        ./hosts/lunar-qualia
        ./pkgs
        ./shells
      ];

      perSystem =
        { pkgs, ... }:
        {
          formatter = pkgs.nixfmt-tree;

          packages.mattpocock-skills = pkgs.callPackage ./pkgs/skill-pool {
            name = "mattpocock-skills";
            src = inputs.mattpocock-skills;
            buckets = [
              "engineering"
              "productivity"
            ];
          };

          packages.loom-skills = pkgs.callPackage ./pkgs/skill-pool {
            name = "loom-skills";
            src = inputs.loom-skills;
          };
        };
    };
}
