{ inputs, ... }:
{
  flake.modules.homeManager.desktop-utils =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      palette =
        (lib.importJSON "${config.catppuccin.sources.palette}/palette.json")
        .${config.catppuccin.flavor}.colors;
      c = name: palette.${name}.hex;
      accent = c config.catppuccin.accent;
    in
    {
      imports = [ inputs.luciole.homeModules.default ];
      programs.luciole = {
        enable = true;
        settings = {
          schema_version = 1;
          browser = {
            always_show_status_bar = true;
            always_show_tab_bar = false;
            background_opacity = config.var.opacity;
            corner_radius_scale = 2.0;
            show_permanent_deletion = true;
            show_preview = false;
            show_sidebar = true;
            thumbnail_policy = "all";
            view_mode = "grid";
          };
        };
      };
      xdg.configFile."luciole/colors.toml".source =
        (pkgs.formats.toml { }).generate "luciole-colors.toml"
          {
            colors = {
              primary = accent;
              on_primary = c "crust";
              primary_container = c "surface1";
              on_primary_container = c "text";

              secondary = c "lavender";
              on_secondary = c "crust";
              secondary_container = c "surface0";
              on_secondary_container = c "subtext1";

              tertiary = c "mauve";
              on_tertiary = c "crust";
              tertiary_container = c "surface1";
              on_tertiary_container = c "text";

              error = c "red";
              on_error = c "crust";
              error_container = c "surface1";
              on_error_container = c "red";

              surface = c "base";
              surface_container_low = c "mantle";
              surface_container = c "surface0";
              surface_container_high = c "surface0";
              surface_container_highest = c "surface2";
              on_surface = c "text";
              on_surface_variant = c "subtext0";

              outline_variant = c "surface1";
              hover = "${accent}40";
              on_hover = c "text";
              shadow = c "crust";
              scrim = c "crust";
            };
          };
      xdg.dataFile."dbus-1/services/org.freedesktop.FileManager1.service".source =
        "${config.programs.luciole.package}/share/dbus-1/services/dev.noctalia.luciole.FileManager1.service";
    };
}
