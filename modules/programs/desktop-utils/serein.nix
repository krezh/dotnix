{
  flake.modules.homeManager.desktop-utils =
    { lib, pkgs, ... }:
    {
      home.packages = [ pkgs.serein ];

      autostart.apps.serein = {
        exec = lib.getExe pkgs.serein;
        after = [
          "network-online.target"
          "island.service"
        ];
        wants = [ "network-online.target" ];
        requires = [ "island.service" ];
        delay = 2;
      };
    };
}
