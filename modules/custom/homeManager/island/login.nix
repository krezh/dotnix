{
  flake.modules.nixos.modules =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      requested = lib.filterAttrs (
        _: home: home.homeModules.island.login.enable or false
      ) config.home-manager.users;
      greeted = lib.filterAttrs (_: home: home.homeModules.island.enable or false) requested;
      user = lib.head (lib.attrNames greeted);
      home = greeted.${user};
      inherit (home.homeModules) island;
      umbriel = home.programs.umbriel.settings;
      state = "/var/cache/island-greet";
      umbrielConfig = (pkgs.formats.toml { }).generate "island-login-umbriel.toml" (
        lib.recursiveUpdate {
          general.show_cheatsheet = false;
          input.keyboard = umbriel.input.keyboard or { };
          output = umbriel.output or { };
        } island.login.umbrielSettings
      );
      greet = lib.escapeShellArgs [
        (lib.getExe island.package)
        "greet"
        "--user"
        user
        "--sessions"
        "${config.services.displayManager.sessionData.desktops}/share/wayland-sessions"
        "--config"
        "${home.xdg.configFile."island/config.toml".source}"
      ];
      greeter = config.services.greetd.settings.default_session.user;
      handoff = "/run/island-login";
      vt = "7";
      splash = config.boot.plymouth.enable;
      plymouth = lib.getExe' config.boot.plymouth.package "plymouth";
      start = lib.optionalString splash "touch ${handoff}/shown; " + "exec ${greet}";
      login = "${lib.getExe config.programs.umbriel.package} -c ${umbrielConfig} -s ${lib.escapeShellArg start}";
      hidden = "\\033[?25l\\033[H\\033[2J";
      systemctl = lib.getExe' config.systemd.package "systemctl";
      takeTerminal = pkgs.writeShellScript "island-login-terminal" ''
        PATH=${
          lib.makeBinPath (
            [
              pkgs.coreutils
              pkgs.kbd
            ]
            ++ lib.optionals splash [
              pkgs.perl
              config.boot.plymouth.package
            ]
          )
        }
        ${lib.optionalString splash ''
          if timeout 2 plymouth --ping; then
            timeout 2 plymouth update --status=island-rest
            sleep 0.35
            perl -e 'open(my $t, "+<", "/dev/tty${vt}") or die $!; ioctl($t, 0x4B3A, 1) or die $!'
            printf '${hidden}' > /dev/tty${vt}
            timeout 3 chvt ${vt} && timeout 3 plymouth deactivate && exit 0
            timeout 5 plymouth quit
          fi
        ''}
        exec chvt ${vt}
      '';
      onOwnTerminal = pkgs.writeShellScript "island-login" ''
        GREETD_SOCK=$(<${handoff}/sock)
        export GREETD_SOCK ISLAND_GREET_HANDOFF=${handoff}
        exec ${login}
      '';
      relay = pkgs.writeShellScript "island-login-relay" ''
        PATH=${lib.makeBinPath [ pkgs.coreutils ]}:$PATH
        terminal=$(stty -g)
        stty -isig -echo
        ${lib.optionalString splash "printf '${hidden}'"}
        rm -f ${handoff}/want
        printf '%s' "$GREETD_SOCK" > ${handoff}/sock
        mkfifo -m 600 ${handoff}/want
        read -r word < ${handoff}/want
        rm -f ${handoff}/want
        stty "$terminal"
        [ "$word" = started ] || exec ${login}
      '';
      sizes = lib.unique (
        lib.concatMap (
          output:
          let
            size = builtins.match "([0-9]+x[0-9]+).*" (output.mode or "");
          in
          lib.optionals (size != null) size
        ) (lib.attrValues (umbriel.output or { }))
      );
      giveUp = pkgs.writeShellScript "island-login-give-up" ''
        [ -p ${handoff}/want ] || exit 0
        exec ${lib.getExe' pkgs.coreutils "timeout"} 2 ${pkgs.runtimeShell} -c 'echo failed > ${handoff}/want'
      '';
    in
    {
      config = lib.mkMerge [
        {
          assertions = lib.mapAttrsToList (name: home: {
            assertion = home.homeModules.island.enable or false;
            message = "homeModules.island.login.enable for ${name} needs homeModules.island.enable.";
          }) requested;
        }
        (lib.mkIf (greeted != { }) {
          assertions = [
            {
              assertion = lib.length (lib.attrNames greeted) == 1;
              message = "island's login screen shows one user, but homeModules.island.login is on for ${lib.concatStringsSep ", " (lib.attrNames greeted)}.";
            }
          ];

          boot.plymouth = lib.mkIf config.boot.plymouth.enable {
            theme = "island";
            themePackages = [
              (if sizes == [ ] then pkgs.island-plymouth else pkgs.island-plymouth.override { inherit sizes; })
            ];
          };

          services.greetd = {
            enable = true;
            settings.default_session.command = "${relay}";
          };

          security.pam.services.island-login = {
            unixAuth = false;
            startSession = true;
          };

          systemd = {
            paths.island-login = {
              description = "Watch for greetd wanting a login";
              wantedBy = [ "multi-user.target" ];
              pathConfig.PathExists = "${handoff}/want";
            };

            services = {
              island-login = {
                description = "island's login screen";
                restartIfChanged = false;
                unitConfig = {
                  StartLimitBurst = 3;
                  StartLimitIntervalSec = 60;
                  OnSuccess = [ "island-login-reset.service" ];
                  OnFailure = [ "island-login-fallback.service" ];
                };
                environment = {
                  XDG_SEAT = "seat0";
                  XDG_SESSION_CLASS = "greeter";
                  XDG_VTNR = vt;
                };
                serviceConfig = {
                  User = greeter;
                  PAMName = "island-login";
                  UnsetEnvironment = [ "SYSTEMD_EXEC_PID" ];
                  TTYPath = "/dev/tty${vt}";
                  StandardInput = "tty";
                  StandardOutput = "journal";
                  ExecStartPre = "+${takeTerminal}";
                  ExecStart = onOwnTerminal;
                  Restart = "on-failure";
                  RestartMode = "direct";
                };
              };

              island-login-reset = {
                description = "Forget the failed starts of island's login screen";
                serviceConfig = {
                  Type = "oneshot";
                  ExecStart = "${systemctl} reset-failed island-login.service";
                };
              };

              island-login-fallback = {
                description = "Show island's login screen on greetd's own terminal";
                serviceConfig = {
                  Type = "oneshot";
                  User = greeter;
                  ExecStartPre = "+${lib.getExe' pkgs.kbd "chvt"} ${toString config.services.greetd.settings.terminal.vt}";
                  ExecStart = "-${giveUp}";
                  ExecStartPost = [
                    "+${systemctl} reset-failed island-login.service"
                    "+${systemctl} restart island-login.path"
                  ];
                };
              };
            };

            tmpfiles.rules = [
              "d ${handoff} 0750 ${greeter} ${greeter} - -"
              "d ${state} 0755 ${greeter} ${greeter} - -"
              "d ${state}/${user} 0750 ${user} ${greeter} - -"
            ];
          };
        })
        (lib.mkIf (greeted != { } && splash) {
          services.greetd.package = pkgs.greetd.overrideAttrs (old: {
            patches = (old.patches or [ ]) ++ [ ./greetd-splash.patch ];
          });

          systemd = {
            paths.island-login-shown = {
              description = "Watch for island's login screen holding the boot splash";
              wantedBy = [ "multi-user.target" ];
              pathConfig.PathExists = "${handoff}/shown";
            };

            timers.plymouth-quit = {
              description = "End the boot splash if the login screen never takes over";
              wantedBy = [ "multi-user.target" ];
              timerConfig.OnActiveSec = 30;
            };

            services = {
              greetd.serviceConfig.Type = lib.mkForce "simple";
              plymouth-quit.wantedBy = lib.mkForce [ ];
              plymouth-quit-wait.wantedBy = lib.mkForce [ ];

              island-login-shown = {
                description = "End the boot splash behind island's login screen";
                serviceConfig = {
                  Type = "oneshot";
                  ExecStart = [
                    "${lib.getExe' pkgs.coreutils "rm"} -f ${handoff}/shown"
                    "-${plymouth} quit --retain-splash"
                  ];
                };
              };
            };
          };
        })
      ];
    };
}
