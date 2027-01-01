{
  flake.modules.homeManager.terminal =
    {
      pkgs,
      config,
      ...
    }:
    let
      inherit (config.catppuccin) flavor;
      themeName = "catppuccin-${flavor}";
    in
    {
      # Reuse Catppuccin's Ghostty palette (Monstar's bundled iTerm2 theme differs); strip Ghostty-only keys.
      xdg.configFile."monstar/themes/${themeName}".source = pkgs.runCommand "monstar-${themeName}" { } ''
        grep -v '^split-divider-color =' \
          "${config.catppuccin.sources.ghostty}/${themeName}.conf" > "$out"
      '';

      homeModules.monstar = {
        enable = true;
        settings = {
          theme = themeName;
          renderer = "vulkan";
          linux-cgroup = "always";
          font-family = config.var.fonts.mono;
          font-size = config.var.fonts.codeSize;
          font-thicken = false;
          background-opacity = config.var.opacity;
          background-opacity-cells = true;
          background-blur = config.var.blur;
          copy-on-select = "clipboard";
          copy-highlight-duration = 0;
          right-click-action = "paste";
          middle-click-action = "primary-paste";
          window-padding-x = 5;
          window-padding-y = 5;
          keybind = [
            "shift+up=unbind"
            "shift+down=unbind"
            "ctrl+insert=copy_to_clipboard"
            "shift+insert=paste_from_clipboard"
          ];
        };
      };
    };
}
