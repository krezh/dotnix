{
  flake.modules.homeManager.modules =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      cfg = config.autostart;

      entryType = lib.types.submodule {
        options = {
          exec = lib.mkOption {
            type = lib.types.str;
          };

          description = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
          };

          after = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [ ];
          };

          wants = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [ ];
          };

          requires = lib.mkOption {
            type = lib.types.listOf lib.types.str;
            default = [ ];
          };

          delay = lib.mkOption {
            type = lib.types.ints.unsigned;
            default = 0;
          };

          restartOnSwitch = lib.mkOption {
            type = lib.types.bool;
            default = true;
          };
        };
      };

      mkService = name: entry: {
        Unit = {
          Description = if entry.description != null then entry.description else name;
          After = [ "graphical-session.target" ] ++ entry.after;
          PartOf = [ "graphical-session.target" ];
          Wants = entry.wants;
          Requires = entry.requires;
          X-SwitchMethod = if entry.restartOnSwitch then null else "keep-old";
        };
        Service = {
          ExecStartPre = lib.optional (entry.delay > 0) "${pkgs.coreutils}/bin/sleep ${toString entry.delay}";
          ExecStart = entry.exec;
        };
      };
    in
    {
      options.autostart = {
        enableXdgAutostart = lib.mkEnableOption "XDG autostart support via systemd-xdg-autostart-generator";

        apps = lib.mkOption {
          type = lib.types.attrsOf entryType;
          default = { };
        };
      };

      config = lib.mkMerge [
        (lib.mkIf cfg.enableXdgAutostart {
          systemd.user.targets.graphical-session = {
            Unit = {
              Wants = [ "xdg-desktop-autostart.target" ];
              Before = [ "xdg-desktop-autostart.target" ];
            };
          };
        })

        (lib.mkIf (cfg.apps != { }) {
          systemd.user.services = lib.mapAttrs mkService cfg.apps // {
            autostart = {
              Unit = {
                After = [ "graphical-session.target" ];
                PartOf = [ "graphical-session.target" ];
                Wants = map (name: "${name}.service") (lib.attrNames cfg.apps);
                X-SwitchMethod = "keep-old";
              };
              Service = {
                Type = "oneshot";
                RemainAfterExit = true;
                ExecStart = "${pkgs.coreutils}/bin/true";
              };
              Install.WantedBy = [ "graphical-session.target" ];
            };
          };
        })
      ];
    };
}
