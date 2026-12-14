{ inputs, ... }:
{
  flake.modules.homeManager.ai =
    { config, pkgs, ... }:
    let
      llm-agents-nix = inputs.llm-agents-nix.packages.${pkgs.stdenv.hostPlatform.system};
    in
    {
      programs.antigravity-cli = {
        enable = true;
        package = llm-agents-nix.antigravity-cli;
        mutableSettings = true;

        context.AGENTS = builtins.readFile ../lib/common-context.md;

        settings = {
          agentMode = "auto";
          allowNonWorkspaceAccess = true;
          notifications = true;
          toolPermission = "proceed-in-sandbox";
        };

        permissions.deny = [
          "command(sudo)"
          "command(nh os switch)"
          "command(kubectl get secret)"
          "command(kubectl get secrets)"
        ];

        mcpServers = {
          konflate.serverUrl = config.programs.mcp.servers.konflate.url;
          mcp-tools.serverUrl = config.programs.mcp.servers.mcp-tools.url;
        };
      };
    };
}
