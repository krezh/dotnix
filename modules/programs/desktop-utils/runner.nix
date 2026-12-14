{
  flake.modules.homeManager.desktop-utils =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      home.packages = [ pkgs.runner ];

      home.file.".claude/.credentials.json" = lib.mkIf config.programs.claude-code.enable {
        source = config.lib.file.mkOutOfStoreSymlink "${config.programs.claude-code.configDir}/.credentials.json";
      };
    };
}
