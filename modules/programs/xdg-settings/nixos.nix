{
  flake.modules.nixos.xdg-settings = {
    xdg = {
      mime.enable = true;
      terminal-exec = {
        enable = true;
        settings.default = [
          "dev.rockorager.monstar.desktop"
          "com.mitchellh.ghostty.desktop"
        ];
      };
    };
  };
}
