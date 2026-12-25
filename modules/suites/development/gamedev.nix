# Capability suite: Game Development (Unity Hub, .NET SDK & VS Code C#/Unity Tooling)
{ ... }:

{
  flake.nixosModules.suite-development-gamedev =
    { pkgs, ... }:
    let
      # Combine .NET 8 (LTS) and .NET 10 SDKs under one DOTNET_ROOT so Unity,
      # C# Dev Kit, and MSBuild resolve both target frameworks without runtime downloads.
      dotnetSdk = pkgs.dotnetCorePackages.combinePackages [
        pkgs.dotnet-sdk_8
        pkgs.dotnet-sdk_10
      ];

      unityHub = pkgs.unityhub.override {
        extraPkgs = _: [ dotnetSdk ];
      };

      # Open-source MCP for Unity bridge (CoplayDev/unity-mcp via uvx)
      unityMcp = pkgs.writeShellApplication {
        name = "unity-mcp";
        runtimeInputs = [ pkgs.uv ];
        text = ''
          export UNITY_MCP_TELEMETRY_ENABLED="''${UNITY_MCP_TELEMETRY_ENABLED:-false}"
          exec uvx --from mcpforunityserver mcp-for-unity --transport stdio "$@"
        '';
      };
    in
    {
      environment.sessionVariables = {
        DOTNET_ROOT = "${dotnetSdk}/share/dotnet";
      };

      environment.systemPackages = [
        unityHub
        dotnetSdk
        unityMcp
      ];

      home-manager.sharedModules = [
        {
          programs.vscode.profiles.default = {
            userSettings = {
              "dotnetAcquisitionExtension.sharedExistingDotnetPath" = "${dotnetSdk}/bin/dotnet";
              "dotnetAcquisitionExtension.existingDotnetPath" = [
                {
                  extensionId = "ms-dotnettools.csharp";
                  path = "${dotnetSdk}/bin/dotnet";
                }
                {
                  extensionId = "ms-dotnettools.csdevkit";
                  path = "${dotnetSdk}/bin/dotnet";
                }
                {
                  extensionId = "visualstudiotoolsforunity.vstuc";
                  path = "${dotnetSdk}/bin/dotnet";
                }
              ];
            };
            extensions = with pkgs.vscode-extensions; [
              ms-dotnettools.vscode-dotnet-runtime
              ms-dotnettools.csharp
              ms-dotnettools.csdevkit
              pkgs.vscode-marketplace.visualstudiotoolsforunity.vstuc
            ];
          };
        }
      ];
    };
}
