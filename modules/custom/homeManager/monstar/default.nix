{
  flake.modules.homeManager.modules =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      cfg = config.homeModules.monstar;

      keyValueFormat = pkgs.formats.keyValue {
        listsAsDuplicateKeys = true;
        mkKeyValue = lib.generators.mkKeyValueDefault { } " = ";
      };
    in
    {
      options.homeModules.monstar = {
        enable = lib.mkEnableOption "Monstar";

        package = lib.mkPackageOption pkgs "monstar" { };

        settings = lib.mkOption {
          inherit (keyValueFormat) type;
          default = { };
          example = lib.literalExpression ''
            {
              theme = "Catppuccin Mocha";
              font-size = 12;
              keybind = [
                "ctrl+insert=copy_to_clipboard"
                "shift+insert=paste_from_clipboard"
              ];
            }
          '';
          description = "Settings written to monstar/config. Lists become repeated keys. See {manpage}`monstar(5)`.";
        };
      };

      config = lib.mkIf cfg.enable {
        home.packages = [ cfg.package ];

        xdg.configFile."monstar/config" = lib.mkIf (cfg.settings != { }) {
          source = keyValueFormat.generate "monstar-config" cfg.settings;
        };
      };
    };
}
