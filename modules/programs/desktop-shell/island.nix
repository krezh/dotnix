{ inputs, ... }:
{
  flake.modules.homeManager.desktop-shell =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      system = pkgs.stdenv.hostPlatform.system;
    in
    {
      homeModules.island = {
        enable = true;
        screensaver.blur = config.var.blur;
        appearance = {
          opacity = config.var.opacity;
          radius = config.var.rounding;
          border = 1;
        };
        bar = {
          widgets = [
            "workspaces"
            "disk"
            "power"
            "molt"
            "ai"
            "ai-chat"
            "media"
            "tray"
            "caffeine"
            "network"
            "bluetooth"
            "audio"
            "headset"
            "zowie"
            "controller"
            "clock"
            "session"
            "notifications"
          ];
          spacing = 0;
          group = [
            "network"
            "bluetooth"
            "audio"
            "headset"
            "zowie"
            "controller"
          ];
          overFullscreen = [
            "disk"
            "power"
            "molt"
            "ai-chat"
          ];
        };

        features = {
          ai = {
            mascot = "lively";
          };
          clipboard.persist = true;
          calendar = {
            calendars = [
              {
                name = "Proton";
                urlFile = config.sops.secrets."proton/calendar".path;
              }
            ];
            holidays.countries = [ { country = "SE"; } ];
            reminders.before = [
              "1w"
              "1d"
              "1h"
            ];
          };
          gotify = {
            enable = true;
            tokenFile = config.sops.secrets."gotify/token".path;
            url = "wss://gotify.plexuz.xyz";
          };
          session.confirm = false;
          workspaces.specialColors = {
            default = "mauve";
            special = "mauve";
          };
          whichKey.menus.browser = [
            {
              key = "a";
              desc = "Ardia";
              cmd = lib.getExe' inputs.ardia.packages.${system}.default "ardia";
            }
            {
              key = "h";
              desc = "Helium";
              cmd = lib.getExe config.programs.helium.finalPackage;
            }
            {
              key = "l";
              desc = "Ladybird";
              cmd = lib.getExe' inputs.ladybird.packages.${system}.default "ladybird";
            }
            {
              key = "z";
              desc = "Zen";
              cmd = lib.getExe config.programs.zen-browser.finalPackage;
            }
          ];
        };
      };
    };
}
