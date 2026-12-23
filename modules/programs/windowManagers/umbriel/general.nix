{ inputs, ... }:
let
  package =
    pkgs:
    inputs.umbriel.packages.${pkgs.stdenv.hostPlatform.system}.default.overrideAttrs (old: {
      patches = (old.patches or [ ]) ++ [ ./live-picture.patch ];
    });
in
{
  flake.modules.nixos.umbriel =
    { pkgs, ... }:
    {
      imports = [ inputs.umbriel.nixosModules.default ];
      programs.umbriel = {
        enable = true;
        package = package pkgs;
      };
    };

  flake.modules.homeManager.umbriel =
    { config, pkgs, ... }:
    {
      imports = [ inputs.umbriel.homeModules.default ];

      services.polkit-gnome.enable = true;

      programs.umbriel = {
        enable = true;
        package = package pkgs;
        settings = {
          general.show_cheatsheet = false;

          environment = {
            QT_WAYLAND_DISABLE_WINDOWDECORATION = "1";
            QT_QPA_PLATFORM = "wayland";
            NIXOS_OZONE_WL = "1";
          };

          input = {
            middle_click_paste = false;
            keyboard = {
              layout = "se";
              variant = "nodeadkeys";
              numlock_toggle = true;
            };
            touchpad = {
              tap = true;
              natural_scroll = false;
              accel_profile = "flat";
              sensitivity = 0.4;
            };
            mouse = {
              accel_profile = "flat";
              sensitivity = 0.4;
            };
            focus.follows_mouse = "off";
          };

          layout = {
            gap = 10;
            extent_presets = [
              0.33333
              0.5
              0.66667
              1.0
            ];
            scrolling = {
              center_focused = "never";
              default_extent_fraction = 0.5;
            };
          };

          appearance = {
            prefer_no_csd = true;
            border_width = config.var.borderSize;
            corner_radius = config.var.rounding;
            shadow = {
              enabled = true;
              softness = 18;
              offset_x = 0;
              offset_y = 0;
            };
            blur = {
              enabled = config.var.blur;
              passes = 4;
              radius = 7;
              noise = 0.01;
              brightness = 1.0;
              contrast = 1.0;
            };
          };

          colors = {
            shadow = "#00000059";
            border = {
              focused = "#89b4fa";
              unfocused = "#1e1e2e00";
            };
          };

          effects.preset.scratchpad_popin = {
            kind = "animation";
            shader = "${./scratchpad-popin.glsl}";
          };

          animation = {
            enabled = true;
            beziers = {
              md3_decel = [
                0.05
                0.7
                0.1
                1
              ];
              glide = [
                0.4
                0.0
                0.1
                1.0
              ];
              late = [
                0.9
                0.0
                0.3
                1.0
              ];
            };
            border = {
              curve = "md3_decel";
              duration_ms = 400;
            };
            springs.smooth = {
              damping = 1.0;
              stiffness = 400;
            };
            windows_move = {
              curve = "glide";
              duration_ms = 300;
            };
            windows_resize = {
              curve = "glide";
              duration_ms = 300;
            };
            windows_in = {
              curve = "late";
              duration_ms = 400;
              style = "popin";
              scale = 0.4;
            };
            windows_out = {
              curve = "spring:1,3000";
              style = "popin";
              scale = 0.4;
            };
            windows_minimize.curve = "smooth";
            windows_opacity.curve = "smooth";
            workspaces.curve = "spring:0.77,240";
            overview = {
              curve = "smooth";
              workspace_curve = "smooth";
            };
            scratchpad = {
              curve = "smooth";
              effect = "scratchpad_popin";
              dim = 0.2;
            };
            dialogs = {
              curve = "smooth";
              dim = 0.5;
            };
            layers = {
              enabled = true;
              curve = "smooth";
            };
            windows_drag = {
              physics = true;
              stiffness = 200.0;
              damping = 12.0;
              coupling = 0.0;
              pointer_response = 0.2;
              max_displacement_px = 160.0;
            };
          };
        };
      };
    };
}
