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
      codexWrapped =
        pkgs.writeShellScriptBin "codex" ''
          set -euo pipefail
          ${lib.optionalString pkgs.stdenv.hostPlatform.isLinux ''
            export PATH="${pkgs.bubblewrap}/bin:$PATH"
          ''}
          # GUI launchers may not inherit Home Manager's session variables.
          ${lib.optionalString config.home.preferXdgDirectories ''
            if [ -z "''${CODEX_HOME:-}" ]; then
              export CODEX_HOME=${lib.escapeShellArg "${config.xdg.configHome}/codex"}
            fi
          ''}
          if [ "''${ISLAND_AI_USAGE:-}" != 1 ]; then
            export PATH="${pkgs.infisical}/bin:$PATH"
            ${builtins.readFile ../lib/memini-env.sh}
            if [ -r "${config.sops.secrets."opentodo/token".path}" ]; then
              export OPENTODO_API_TOKEN="$(cat "${config.sops.secrets."opentodo/token".path}")"
            fi
          fi
          exec ${lib.getExe llm-agents-nix.codex} "$@"
        ''
        // {
          version = lib.getVersion llm-agents-nix.codex;
        };
    in
    {
      programs.codex = {
        enable = true;
        package = codexWrapped;
        mutableSettings = true;

        context = ''
          ${builtins.readFile ../lib/common-context.md}
          # Memory
          - Use the `memini` MCP server for all persistent cross-session memory operations.
            If memini is unavailable, proceed without persistent memory.
        '';

        settings = {
          approval_policy = "on-request";
          sandbox_mode = "workspace-write";
          check_for_update_on_startup = false;
        };
      };
    };
}
