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
      inherit (pkgs.stdenv.hostPlatform) system;
    in
    {
      homeModules.island = {
        enable = true;
        settings = {
          screensaver.blur = config.var.blur;
          appearance = {
            inherit (config.var) opacity;
            radius = config.var.rounding;
            border = 1;
          };
          bar = {
            widgets = [
              "workspaces"
              "disk"
              "power"
              "molt"
              "downloads"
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
            over_fullscreen = [
              "disk"
              "power"
              "molt"
              "downloads"
              "ai-chat"
            ];
          };

          features = {
            ai.mascot = "lively";
            clipboard.persist = true;
            clock = {
              calendars = [
                {
                  name = "Proton";
                  url_file = config.sops.secrets."proton/calendar".path;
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
              token_file = config.sops.secrets."gotify/token".path;
              url = "wss://gotify.plexuz.xyz";
            };
            session.confirm = false;
            workspaces.special_colors = {
              default = "mauve";
              special = "mauve";
            };
            which-key.menus.browser = [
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
    };
}
