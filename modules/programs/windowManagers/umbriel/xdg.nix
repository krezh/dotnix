{
  flake.modules.homeManager.umbriel =
    { pkgs, osConfig, ... }:
    {
      xdg.portal = {
        enable = true;
        extraPortals = [
          osConfig.programs.umbriel.portalPackage
          pkgs.xdg-desktop-portal-gtk
        ];
        config.umbriel = {
          default = [
            "umbriel"
            "gtk"
          ];
          "org.freedesktop.impl.portal.FileChooser" = [
            "luciole"
            "gtk"
          ];
          "org.freedesktop.impl.portal.Print" = "gtk";
        };
      };
    };
}
