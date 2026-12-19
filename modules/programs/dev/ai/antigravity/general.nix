{ inputs, ... }:
{
  flake.modules.homeManager.ai =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      llm-agents-nix = inputs.llm-agents-nix.packages.${pkgs.stdenv.hostPlatform.system};
      antigravityOpentodoMcp = pkgs.writeShellScript "antigravity-opentodo-mcp" ''
        set -euo pipefail
        umask 077

        token_file=${lib.escapeShellArg config.sops.secrets."opentodo/token".path}
        mcp_config=${lib.escapeShellArg "${config.home.homeDirectory}/.gemini/config/mcp_config.json"}

        if [ ! -r "$token_file" ]; then
          echo "antigravity-opentodo-mcp: $token_file is not readable; skipping" >&2
          exit 0
        fi

        mkdir -p "$(dirname "$mcp_config")"
        if [ ! -s "$mcp_config" ]; then
          printf '{}\n' >"$mcp_config"
        fi

        tmp=$(mktemp "$(dirname "$mcp_config")/.mcp_config.json.XXXXXX")
        trap 'rm -f "$tmp"' EXIT
        chmod 600 "$tmp"

        ${lib.getExe pkgs.jq} \
          --arg url ${lib.escapeShellArg config.programs.mcp.servers.opentodo.url} \
          --rawfile token "$token_file" \
          '.mcpServers.opentodo = {
            serverUrl: $url,
            headers: {
              Authorization: ("Bearer " + ($token | sub("[\r\n]+$"; "")))
            }
          }' \
          "$mcp_config" >"$tmp"

        mv -f "$tmp" "$mcp_config"
      '';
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

      # agy sends HTTP header values verbatim instead of expanding env vars, so
      # merge the sops-decrypted opentodo token into the mutable mcp_config.json.
      home.activation.antigravityOpentodoMcp =
        lib.hm.dag.entryAfter [ "antigravitySettings" "sops-nix" ]
          ''
            run ${antigravityOpentodoMcp}
          '';
    };
}
