{
  flake.modules.homeManager.desktop-utils = {
    services.kdeconnect = {
      enable = true;
      indicator = true;
    };
    xdg.configFile."autostart/org.kde.kdeconnect.daemon.desktop".text = ''
      [Desktop Entry]
      Type=Application
      Name=KDE Connect
      Hidden=true
    '';
  };
  flake.modules.nixos.desktop-utils = {
    networking.firewall =
      let
        kde-connect = [
          {
            from = 1714;
            to = 1764;
          }
        ];
      in
      {
        allowedTCPPortRanges = kde-connect;
        allowedUDPPortRanges = kde-connect;
      };
  };
}
