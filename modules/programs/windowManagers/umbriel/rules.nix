{
  flake.modules.homeManager.umbriel =
    { lib, ... }:
    let
      halfSize = {
        width = 0.5;
        height = 0.5;
      };
      dialogLook = {
        default_floating = true;
        default_floating_size = halfSize;
      };

      game = {
        default_workspace = "3";
        opacity = 1.0;
        blur = false;
        background_render = true;
      };
      media = {
        opacity = 1.0;
        blur = false;
      };
    in
    {
      programs.umbriel.settings = {
        workspace = map (n: {
          name = toString n;
          home_output = if n <= 3 then "DP-1" else "DP-2";
          persistent = n == 1 || n == 4;
        }) (lib.range 1 6);

        window_rule = [
          {
            match.app_id = "";
            blur = true;
            blur_popups = true;
            blur_ignore_alpha = 0.2;
          }
          (game // { match.app_id = "^(gamescope|steam_proton|steam_app_default|steam_app_[0-9]+)$"; })
          (game // { match.xdg_tag = "^(proton-game)$"; })
          (game // { match.content_type = "game"; })
          {
            match.app_id = "^(zen.*|firefox|chromium|chrome|vivaldi-stable|helium|ardia.*|org\\.ladybird\\.Ladybird|brave-browser)$";
            opacity = 1.0;
          }
          (media // { match.app_id = "^(mpv|plex|org\\.jellyfin\\.JellyfinDesktop)$"; })
          (media // { match.content_type = "photo"; })
          (media // { match.content_type = "video"; })
          {
            match.app_id = "^(cz\\.viceverse\\.serein|vesktop|legcord|discord)$";
            default_workspace = "4";
            default_focused = false;
          }
          (dialogLook // { match.app_id = "^xdg-desktop-portal-gtk$"; })
          (
            dialogLook
            // {
              match.title = "^((Select|Open)( a)? (File|Folder)(s)?|File (Operation|Upload)( Progress)?|.* Properties|Export Image as PNG|GIMP Crash Debug|Save As|Library|Select the game's \\.exe)$";
            }
          )
          {
            match.is_alone = true;
            border_width = 0;
            default_maximize = true;
          }
          {
            match.title = "^Discord Popout$";
            opacity = 1.0;
          }
          {
            match.app_id = "^(pinentry.*|Rofi)$";
            default_focused = true;
          }
          {
            match.app_id = "^(org\\.gnome\\.FileRoller|file-roller|org\\.libvips\\.vipsdisp)$";
            default_floating = true;
          }
          {
            match.app_id = "^(floatTerm|com\\.floatterm\\.floatterm)$";
            default_floating = true;
            default_floating_size = halfSize;
          }
          {
            match.app_id = "^net\\.nokyan\\.Resources$";
            default_floating = true;
            default_pinned = true;
            default_floating_size = halfSize;
          }
          {
            match = {
              app_id = "^firefox$";
              title = "^Picture-in-Picture$";
            };
            default_floating = true;
          }
        ];

        layer_rule = [
          {
            match.namespace = "^(island-screensaver|hyprpicker|logout_dialog|chomp-selection|wayfreeze)$";
            blur = false;
          }
          {
            match.namespace = "^chomp-selection$";
            block_capture = true;
          }
          {
            match.namespace = "^island(-preview)?$";
            blur_optimized = false;
          }
        ];
      };
    };
}
