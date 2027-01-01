{
  flake.modules.homeManager.ai =
    { config, ... }:
    {
      programs.codex.enableMcpIntegration = true;
      programs.codex.settings.mcp_servers = {
        # Override the shared opentodo entry: Codex does not expand env vars in http_headers.
        opentodo = {
          inherit (config.programs.mcp.servers.opentodo) url;
          bearer_token_env_var = "OPENTODO_API_TOKEN";
        };
        memini = {
          url = "https://memini.plexuz.xyz/mcp";
          bearer_token_env_var = "MEMINI_API_KEY";
          env_http_headers = {
            "X-Memini-Home" = "MEMINI_HOME";
          };
        };
      };
    };
}
