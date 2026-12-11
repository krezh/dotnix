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
      hyprlock = lib.getExe config.programs.hyprlock.package;
      slumber = lib.getExe config.homeModules.slumber.package;
      dpms = lib.getExe (
        pkgs.writeShellApplication {
          name = "dpms";
          text = ''
            state=''${1:?missing dpms state}
            case "$state" in
              on | off) ;;
              *)
                printf 'unknown dpms state: %s\n' "$state" >&2
                exit 2
                ;;
            esac

            umbriel_socket=''${UMBRIEL_SOCKET:-}
            if [[ -n "$umbriel_socket" && -S "$umbriel_socket" ]]; then
              exec ${
                lib.getExe inputs.umbriel.packages.${pkgs.stdenv.hostPlatform.system}.default
              } msg "dpms-$state"
            fi

            hyprland_signature=''${HYPRLAND_INSTANCE_SIGNATURE:-}
            if [[ -n "$hyprland_signature" && -S "''${XDG_RUNTIME_DIR:?}/hypr/$hyprland_signature/.socket.sock" ]]; then
              exec hyprctl dispatch "hl.dsp.dpms({ action = \"$state\" })"
            fi

            printf 'unsupported compositor session\n' >&2
            exit 2
          '';
        }
      );
    in
    {
      services.hypridle = {
        enable = true;
        settings = {
          general = {
            after_sleep_cmd = "${dpms} on";
            ignore_dbus_inhibit = false;
            lock_cmd = "${hyprlock}";
          };
          listener =
            (lib.optional config.homeModules.slumber.enable {
              timeout = 10 * 60;
              on-timeout = "${slumber}";
            })
            ++ [
              {
                timeout = 15 * 60;
                on-timeout = "${hyprlock}";
              }
              {
                timeout = 20 * 60;
                on-timeout = "${dpms} off";
                on-resume = "${dpms} on";
              }
              {
                timeout = 30 * 60;
                on-timeout = "systemctl suspend";
              }
            ];
        };
      };
    };
}
