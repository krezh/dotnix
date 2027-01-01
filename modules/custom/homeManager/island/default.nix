{
  imports = [ ./login.nix ];

  flake.modules.homeManager.modules =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      cfg = config.homeModules.island;
      toml = pkgs.formats.toml { };
      wallpaper = config.homeModules.awww-random.settings;
      wallpaperKinds = {
        slide_left = "left";
        slide_right = "right";
        slide_up = "top";
        slide_down = "bottom";
        instant = "none";
      };
      rawConfigFile = toml.generate "island-raw.toml" cfg.settings;
      configFile = pkgs.runCommand "island.toml" { } ''
        ${lib.getExe cfg.package} check ${rawConfigFile}
        cp ${rawConfigFile} $out
      '';
      downloads = cfg.features.downloads;
      commandOf =
        program:
        lib.mkIf (program.enable or false) { command = lib.mkDefault (lib.getExe program.package); };
    in
    {
      options.homeModules.island = {
        enable = lib.mkEnableOption "island, a dynamic island status bar and notification daemon for Hyprland and umbriel";

        package = lib.mkOption {
          type = lib.types.package;
          default = pkgs.island;
          description = "island derivation to use.";
        };

        settings = lib.mkOption {
          inherit (toml) type;
          default = { };
          example = {
            appearance.radius = 15;
            features.session.confirm = false;
          };
          description = "Contents of island's config.toml, checked by `island check` when it is built. What is left out takes island's default.";
        };

        login = {
          enable = lib.mkEnableOption "island's login screen for this user, shown in umbriel through greetd in place of a display manager";
          umbrielSettings = lib.mkOption {
            inherit (toml) type;
            default = { };
            description = "Further umbriel settings for the login screen, beside the outputs and keyboard taken from programs.umbriel.settings.";
          };
        };

        features.downloads = {
          enable = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Download files from island, which runs aria2-next for each while it downloads.";
          };
          package = lib.mkOption {
            type = lib.types.package;
            default = pkgs.aria2-next;
            defaultText = lib.literalExpression "pkgs.aria2-next";
            description = "aria2-next derivation that does the downloading.";
          };
          directory = lib.mkOption {
            type = lib.types.str;
            default = "${config.home.homeDirectory}/Downloads";
            defaultText = lib.literalExpression ''"''${config.home.homeDirectory}/Downloads"'';
            description = "Folder downloads go to.";
          };
        };

        features.ai = {
          sessions.enable = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Follow Claude Code sessions through their hooks and answer their permission requests and questions from island.";
          };
          claude = {
            hooks.enable = lib.mkOption {
              type = lib.types.bool;
              default = cfg.features.ai.sessions.enable && config.programs.claude-code.enable;
              defaultText = lib.literalExpression "features.ai.sessions.enable && programs.claude-code.enable";
              description = ''
                Wire programs.claude-code to island: install island's plugin, whose hooks hand it
                every session event, pass the status line through island for its usage, and turn
                off Claude Code's own notifications, which island's alerts replace.
              '';
            };
            statusLine = lib.mkOption {
              type = lib.types.nullOr lib.types.str;
              default = null;
              example = lib.literalExpression "lib.getExe pkgs.claude-usage-bar";
              description = "Status line command that still draws Claude Code's status line once island has read it; null leaves it empty.";
            };
          };
        };
      };

      config = lib.mkIf cfg.enable {
        homeModules.island.settings = {
          appearance = lib.mkIf (config.gtk.iconTheme != null) {
            icon_theme = lib.mkDefault config.gtk.iconTheme.name;
          };
          features.ai = {
            sessions.enable = cfg.features.ai.sessions.enable;
            claude = commandOf config.programs.claude-code;
            agy = commandOf (config.programs.antigravity-cli or { });
            codex = commandOf (config.programs.codex or { });
          };
          features.downloads = {
            command = if downloads.enable then lib.getExe downloads.package else "";
            inherit (downloads) directory;
          };
          lock.transition = lib.mapAttrs (_: lib.mkDefault) {
            kind = wallpaperKinds.${wallpaper.transition} or wallpaper.transition;
            position = lib.replaceStrings [ "_" ] [ "-" ] wallpaper.transitionPos;
            fps = wallpaper.transitionFPS;
            step = wallpaper.transitionStep;
          };
        };

        programs.claude-code = lib.mkIf cfg.features.ai.claude.hooks.enable {
          plugins.island = "${cfg.package}/share/island/claude-code";
          settings = {
            statusLine = {
              type = "command";
              command = lib.concatStringsSep " " (
                [
                  (lib.getExe cfg.package)
                  "ai-hook"
                  "StatusLine"
                ]
                ++ lib.optionals (cfg.features.ai.claude.statusLine != null) [
                  "--"
                  cfg.features.ai.claude.statusLine
                ]
              );
            };
            preferredNotifChannel = "notifications_disabled";
          };
        };

        home.packages = [ cfg.package ];

        xdg.configFile."island/config.toml".source = configFile;

        systemd.user.services.island = {
          Unit = {
            Description = "island dynamic island status bar";
            After = [ "graphical-session.target" ];
            PartOf = [ "graphical-session.target" ];
            ConditionEnvironment = [
              "|HYPRLAND_INSTANCE_SIGNATURE"
              "|UMBRIEL_SOCKET"
            ];
            X-Reload-Triggers = [ "${configFile}" ];
            StartLimitIntervalSec = 0;
          };
          Service = {
            ExecStart = "${lib.getExe cfg.package} --config ${config.xdg.configHome}/island/config.toml";
            ExecReload = "${lib.getExe cfg.package} ctl reload";
            Restart = "on-failure";
            RestartSec = 1;
            RestartSteps = 5;
            RestartMaxDelaySec = 30;
          };
          Install.WantedBy = [ "graphical-session.target" ];
        };
      };
    };
}
