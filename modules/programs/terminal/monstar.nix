{
  flake.modules.homeManager.terminal =
    { lib, config, ... }:
    {
      homeModules.monstar = {
        enable = true;
        settings = {
          theme = "Catppuccin ${lib.toSentenceCase config.catppuccin.flavor}";
          font-family = config.var.fonts.mono;
          font-size = config.var.fonts.codeSize;
          background-opacity = config.var.opacity;
          background-opacity-cells = true;
          background-blur = config.var.blur;
          copy-on-select = "clipboard";
          window-padding-x = 5;
          window-padding-y = 5;
        };
      };
    };
}
