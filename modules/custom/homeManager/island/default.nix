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
      island = home.homeModules.island;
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
      widget = lib.types.enum [
        "tray"
        "clock"
        "notifications"
        "audio"
        "media"
        "molt"
        "ai"
        "ai-chat"
        "headset"
        "zowie"
        "controller"
        "caffeine"
        "disk"
        "power"
        "session"
        "clipboard"
        "visualizer"
        "network"
        "bluetooth"
        "workspaces"
      ];
      sessionActions = [
        "lock"
        "logout"
        "suspend"
        "hibernate"
        "reboot"
        "shutdown"
      ];
      aiSources = [
        "claude"
        "agy"
        "codex"
      ];
      whichKeyEntry = lib.types.submodule {
        options = {
          key = lib.mkOption {
            type = lib.types.strMatching ".";
            description = "One character that picks this entry; case matters.";
          };
          desc = lib.mkOption {
            type = lib.types.str;
            description = "What the entry is called in the menu.";
          };
          cmd = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            description = "Shell command run through `sh -c`; set this or submenu.";
          };
          submenu = lib.mkOption {
            type = lib.types.listOf whichKeyEntry;
            default = [ ];
            description = "Entries of a further menu this key opens; set this or cmd.";
          };
        };
      };
      whichKeyToml =
        entry:
        {
          inherit (entry) key desc;
        }
        // lib.optionalAttrs (entry.cmd != null) { inherit (entry) cmd; }
        // lib.optionalAttrs (entry.submenu != [ ]) { submenu = map whichKeyToml entry.submenu; };
      unset =
        type: description:
        lib.mkOption {
          type = lib.types.nullOr type;
          default = null;
          description = "${description} Unset, island's default applies, and the panel can change it where it offers a control for it.";
        };
      namedColor = lib.types.enum [
        "mauve"
        "sapphire"
        "peach"
        "green"
        "pink"
        "teal"
        "yellow"
        "lavender"
        "flamingo"
        "blue"
        "sky"
        "maroon"
      ];
      reminderOptions =
        otherwise:
        let
          option =
            type: description:
            lib.mkOption {
              type = lib.types.nullOr type;
              default = null;
              description = "${description} ${otherwise}";
            };
        in
        {
          enable = option lib.types.bool "Whether events are reminded of.";
          before = option (lib.types.nonEmptyListOf (lib.types.strMatching "[0-9]+[mhdw]")) "How long before an event its reminders come, such as [ \"10m\" \"1h\" \"1d\" ].";
          allDay = option (lib.types.listOf (
            lib.types.submodule {
              options = {
                daysBefore = lib.mkOption {
                  type = lib.types.ints.unsigned;
                  default = 0;
                  description = "How many days before the event's first day; 0 is that day itself.";
                };
                at = lib.mkOption {
                  type = lib.types.strMatching "([01][0-9]|2[0-3]):[0-5][0-9]";
                  example = "09:00";
                  description = "The time of day the reminder comes.";
                };
              };
            }
          )) "When whole-day events are reminded of; [ ] leaves only their own alarms.";
          useEventAlarms = option lib.types.bool "Whether an event's own alarms win over before and allDay.";
        };
      remindersToml = reminders: {
        inherit (reminders) enable before;
        all_day = lib.mapNullable (map (each: {
          inherit (each) at;
          days_before = each.daysBefore;
        })) reminders.allDay;
        use_event_alarms = reminders.useEventAlarms;
      };
      calendarEntry = lib.types.submodule {
        options = {
          name = lib.mkOption {
            type = lib.types.str;
            description = "What the calendar is called in the panel.";
          };
          urlFile = lib.mkOption {
            type = lib.types.nullOr lib.types.path;
            default = null;
            example = "/run/secrets/calendar/work";
            description = "Path to a file holding the calendar's ICS link, such as a sops-nix secret. A calendar has this or path.";
          };
          path = lib.mkOption {
            type = lib.types.nullOr (lib.types.strMatching "(/|~/).*");
            default = null;
            example = "~/.local/share/calendars/work";
            description = "An .ics file, or a folder of them such as vdirsyncer keeps, read again whenever it changes.";
          };
          username = lib.mkOption {
            type = lib.types.nullOr lib.types.str;
            default = null;
            description = "The name the calendar's server asks for, with passwordFile.";
          };
          passwordFile = lib.mkOption {
            type = lib.types.nullOr lib.types.path;
            default = null;
            example = "/run/secrets/calendar/password";
            description = "Path to a file holding the password that goes with username.";
          };
          tokenFile = lib.mkOption {
            type = lib.types.nullOr lib.types.path;
            default = null;
            example = "/run/secrets/calendar/token";
            description = "Path to a file holding the bearer token the calendar's server asks for.";
          };
          color = unset namedColor "The calendar's color.";
          show = unset lib.types.bool "Whether the calendar's events show.";
          syncSeconds = lib.mkOption {
            type = lib.types.nullOr (lib.types.ints.between 60 86400);
            default = null;
            description = "How often, in seconds, this calendar is fetched. Unset, syncSeconds applies, or without it what the calendar asks for, from every 15 minutes to once a day.";
          };
          reminders = reminderOptions "Unset, as calendar.reminders.";
        };
      };
      holidayCountry = lib.types.submodule {
        options = {
          country = lib.mkOption {
            type = lib.types.strMatching "[A-Z]{2}";
            example = "SE";
            description = "The country's two-letter code.";
          };
          region = unset lib.types.str "The region whose holidays show, by its code, such as BY for Bavaria.";
          categories = unset (lib.types.listOf lib.types.str) "Which kinds of holidays show, such as public, de_facto, optional or bank; each country has its own.";
          color = unset (lib.types.either namedColor (
            lib.types.enum [ "red" ]
          )) "The color of the country's holidays.";
        };
      };
      withoutNulls = lib.filterAttrsRecursive (_: value: value != null);
      calendar = cfg.features.calendar;
      wallpaper = config.homeModules.awww-random;
      wallpaperKinds = {
        slide_left = "left";
        slide_right = "right";
        slide_up = "top";
        slide_down = "bottom";
        instant = "none";
      };
      rawConfigFile = toml.generate "island-raw.toml" (lib.recursiveUpdate configured cfg.settings);
      configFile = pkgs.runCommand "island.toml" { } ''
        ${lib.getExe cfg.package} check ${rawConfigFile}
        cp ${rawConfigFile} $out
      '';
      configured = {
        bar = {
          inherit (cfg.bar)
            widgets
            spacing
            group
            rim
            ;
          over_fullscreen = cfg.bar.overFullscreen;
        };
        appearance = {
          inherit (cfg.appearance)
            opacity
            radius
            power
            border
            shadow
            ;
          icon_theme = cfg.appearance.iconTheme;
        };
        features = {
          battery = {
            inherit (cfg.features.battery) notify low critical;
          };
          disk = {
            inherit (cfg.features.disk) paths;
            low_gib = cfg.features.disk.lowGib;
          };
          notifications = {
            privacy = {
              inherit (cfg.features.notifications.privacy) private;
              private_apps = cfg.features.notifications.privacy.privateApps;
              hide_on_lock = cfg.features.notifications.privacy.hideOnLock;
            };
            history_days = cfg.features.notifications.historyDays;
            timeout_seconds = cfg.features.notifications.timeoutSeconds;
            chime = {
              inherit (cfg.features.notifications.chime) sound volume;
            };
          };
          idle = {
            inherit (cfg.features.idle)
              enable
              screensaver
              lock
              suspend
              grace
              ;
            screens_off = cfg.features.idle.screensOff;
          };
          visualizer = {
            inherit (cfg.features.visualizer) glow;
          };
          ai = {
            inherit (cfg.features.ai) sources mascot;
            refresh_minutes = cfg.features.ai.refreshMinutes;
            widget = {
              inherit (cfg.features.ai.widget) display;
              show_badge = cfg.features.ai.widget.showBadge;
            };
            alerts = {
              inherit (cfg.features.ai.alerts) notifications;
              high_usage_threshold = cfg.features.ai.alerts.highUsageThreshold;
              pace_alerts = cfg.features.ai.alerts.paceAlerts;
            };
            sessions = {
              inherit (cfg.features.ai.sessions) enable;
              answer_seconds = cfg.features.ai.sessions.answerSeconds;
            };
            chat = {
              inherit (cfg.features.ai.chat) model;
              word_suggestions = cfg.features.ai.chat.wordSuggestions;
            };
            claude = {
              inherit (cfg.features.ai.claude) command;
              disabled_limits = cfg.features.ai.claude.disabledLimits;
              permissions = {
                inherit (cfg.features.ai.claude.permissions) tools allow deny;
              };
            };
            agy = {
              inherit (cfg.features.ai.agy) command;
              disabled_limits = cfg.features.ai.agy.disabledLimits;
              permissions = {
                inherit (cfg.features.ai.agy.permissions)
                  mode
                  allow
                  ask
                  deny
                  ;
              };
            };
            codex = {
              inherit (cfg.features.ai.codex) command;
              disabled_limits = cfg.features.ai.codex.disabledLimits;
            };
          };
          session = {
            inherit (cfg.features.session) actions confirm commands;
          };
          launcher = {
            inherit (cfg.features.launcher) terminal;
          };
          which-key = {
            menus = lib.mapAttrs (_: map whichKeyToml) cfg.features.whichKey.menus;
          };
          clipboard = {
            history = {
              inherit (cfg.features.clipboard.history) images;
              max_entries = cfg.features.clipboard.history.maxEntries;
              max_total_mb = cfg.features.clipboard.history.maxTotalMb;
              max_item_mb = cfg.features.clipboard.history.maxItemMb;
            };
            inherit (cfg.features.clipboard) persist;
            paste = {
              inherit (cfg.features.clipboard.paste) keys terminals;
              terminal_keys = cfg.features.clipboard.paste.terminalKeys;
            };
          };
          system.storage = {
            inherit (cfg.features.system.storage) partitions;
            hidden_partitions = cfg.features.system.storage.hiddenPartitions;
          };
          network = {
            latency_target = cfg.features.network.latencyTarget;
            dns_probe = cfg.features.network.dnsProbe;
          };
          workspaces = {
            special_colors = cfg.features.workspaces.specialColors;
          };
          clock = withoutNulls {
            inherit (calendar) enable;
            sync_seconds = calendar.syncSeconds;
            allow_adding = calendar.allowAdding;
            week_start = calendar.weekStart;
            inherit (calendar) addresses maps;
            calendars = map (
              entry:
              withoutNulls {
                inherit (entry)
                  name
                  color
                  show
                  path
                  username
                  ;
                url_file = lib.mapNullable toString entry.urlFile;
                password_file = lib.mapNullable toString entry.passwordFile;
                token_file = lib.mapNullable toString entry.tokenFile;
                sync_seconds = entry.syncSeconds;
                reminders = remindersToml entry.reminders;
              }
            ) calendar.calendars;
            holidays = {
              inherit (calendar.holidays) enable language;
              color_date = calendar.holidays.colorDate;
              allow_adding = calendar.holidays.allowAdding;
              countries = map withoutNulls calendar.holidays.countries;
            };
            reminders = remindersToml calendar.reminders;
            inherit (calendar) snooze;
            tooltip.next_event = calendar.tooltip.nextEvent;
            dashboard = {
              inherit (calendar.dashboard) enable days;
              max_events = calendar.dashboard.maxEvents;
            };
          };
        }
        // lib.optionalAttrs cfg.features.gotify.enable {
          gotify = {
            inherit (cfg.features.gotify) url;
            token_file = toString cfg.features.gotify.tokenFile;
            min_priority = cfg.features.gotify.minPriority;
            auto_delete = cfg.features.gotify.autoDelete;
            sync_seconds = cfg.features.gotify.syncSeconds;
          };
        };
        lock = {
          inherit (cfg.lock)
            blur
            tint
            grace
            transition
            ;
          flow = cfg.lock.flow;
          before_sleep = cfg.lock.beforeSleep;
        };
        screensaver = withoutNulls {
          inherit (cfg.screensaver)
            fps
            speed
            opacity
            blur
            clock
            fade
            ;
          clock_drift = cfg.screensaver.clockDrift;
          span_outputs = cfg.screensaver.spanOutputs;
          motion_threshold = cfg.screensaver.motionThreshold;
        };
        log = {
          inherit (cfg.log) level;
        };
      };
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
            features.ai.chat.ignore_apps = [ "org.keepassxc.KeePassXC" ];
          };
          description = "Settings written to config.toml as they are, over those of the other options.";
        };

        bar = {
          widgets = lib.mkOption {
            type = lib.types.listOf widget;
            default = [
              "tray"
              "molt"
              "ai"
              "headset"
              "zowie"
              "controller"
              "audio"
              "caffeine"
              "media"
              "clock"
              "session"
              "notifications"
            ];
            description = "Widgets in the bar, left to right.";
          };
          spacing = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 4;
            description = "Gap between bar widget highlights in pixels.";
          };
          group = lib.mkOption {
            type = lib.types.listOf widget;
            default = [ ];
            description = "Widgets that share one surface wherever they sit side by side, and open the dashboard.";
          };
          overFullscreen = lib.mkOption {
            type = lib.types.listOf widget;
            default = [ ];
            example = [
              "disk"
              "molt"
            ];
            description = "Widgets whose droplets stay visible over a fullscreen window, which otherwise hides the island. Each must also be in `widgets`.";
          };
          rim = lib.mkOption {
            type = lib.types.enum [ "workspaces" ];
            default = "workspaces";
            description = "Feature shown along the island's bottom rim, which also answers scrolling over the bar where no widget does. With workspaces, special workspaces show along the top edge.";
          };
        };

        appearance = {
          opacity = lib.mkOption {
            type = lib.types.numbers.between 0 1;
            default = 0.45;
            description = "Opacity of the island body.";
          };

          radius = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 28;
            description = "Corner radius in pixels.";
          };

          power = lib.mkOption {
            type = lib.types.numbers.positive;
            default = 2;
            description = "Corner superellipse power: 2 is circular, 4 a squircle.";
          };

          border = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 1;
            description = "Width of the outline around the island, popovers and cards, in pixels; 0 turns it off.";
          };

          shadow = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 1;
            description = "Strength of the island's drop shadow; 0 turns it off.";
          };

          iconTheme = lib.mkOption {
            type = lib.types.str;
            default = if config.gtk.iconTheme != null then config.gtk.iconTheme.name else "hicolor";
            defaultText = lib.literalExpression ''config.gtk.iconTheme.name or "hicolor"'';
            description = "Icon theme used for tray icons, app icons and bar glyphs.";
          };
        };

        screensaver = {
          fps = lib.mkOption {
            type = lib.types.nullOr (lib.types.ints.between 15 240);
            default = null;
            description = "The most frames a second, rounded on each output to a whole divisor of its refresh rate. Null draws one for every refresh.";
          };
          speed = lib.mkOption {
            type = lib.types.numbers.between 0 10;
            default = 1;
            description = "How fast the waves go.";
          };
          opacity = lib.mkOption {
            type = lib.types.numbers.between 0 1;
            default = 0;
            description = "How dark the session behind the waves is.";
          };
          blur = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the compositor blurs the session behind the waves.";
          };
          clock = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the time and the date show.";
          };
          clockDrift = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the time and the date wander slowly, so nothing stands still for hours.";
          };
          spanOutputs = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the waves are one scene across all outputs instead of one on each.";
          };
          motionThreshold = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 5;
            description = "How far the pointer moves before that ends the screensaver, in pixels.";
          };
          fade = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 0.6;
            description = "Seconds the screensaver takes to come in.";
          };
        };
        login = {
          enable = lib.mkEnableOption "island's login screen for this user, shown in umbriel through greetd in place of a display manager";
          umbrielSettings = lib.mkOption {
            inherit (toml) type;
            default = { };
            description = "Further umbriel settings for the login screen, beside the outputs and keyboard taken from programs.umbriel.settings.";
          };
        };
        lock = {
          blur = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 36;
            description = "How softly the lock screen's glass blurs the wallpaper, in pixels on a screen 900 pixels tall.";
          };
          tint = lib.mkOption {
            type = lib.types.numbers.between 0 1;
            default = 0.4;
            description = "How dark the lock screen's glass is.";
          };
          grace = lib.mkOption {
            type = lib.types.numbers.nonnegative;
            default = 0;
            description = "Seconds after locking in which any key or movement unlocks again; `island lock --grace` sets it for one lock.";
          };
          flow = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the wallpaper behind the lock screen's glass slowly flows, with the screensaver's waves in it, rather than lying still.";
          };
          beforeSleep = lib.mkOption {
            type = lib.types.bool;
            default = true;
            description = "Whether the screen is locked before the machine sleeps, which waits for it.";
          };
          transition = {
            kind = lib.mkOption {
              type = lib.types.enum [
                "none"
                "simple"
                "fade"
                "left"
                "right"
                "top"
                "bottom"
                "wipe"
                "wave"
                "grow"
                "center"
                "outer"
              ];
              default = wallpaperKinds.${wallpaper.settings.transition} or wallpaper.settings.transition;
              defaultText = lib.literalExpression "config.homeModules.awww-random.settings.transition";
              description = "awww's transition, so a wallpaper changing behind the lock screen changes the same way.";
            };
            position = lib.mkOption {
              type = lib.types.enum [
                "center"
                "top"
                "bottom"
                "left"
                "right"
                "top-left"
                "top-right"
                "bottom-left"
                "bottom-right"
              ];
              default = lib.replaceStrings [ "_" ] [ "-" ] wallpaper.settings.transitionPos;
              defaultText = lib.literalExpression "config.homeModules.awww-random.settings.transitionPos";
              description = "Where grow starts and outer ends.";
            };
            angle = lib.mkOption {
              type = lib.types.numbers.between 0 360;
              default = 45;
              description = "Angle of wipe and wave in degrees, as awww takes it.";
            };
            seconds = lib.mkOption {
              type = lib.types.numbers.nonnegative;
              default = 3;
              description = "How long the transition takes.";
            };
            fps = lib.mkOption {
              type = lib.types.numbers.positive;
              default = wallpaper.settings.transitionFPS;
              defaultText = lib.literalExpression "config.homeModules.awww-random.settings.transitionFPS";
              description = "Frames per second awww draws it at.";
            };
            step = lib.mkOption {
              type = lib.types.numbers.between 1 255;
              default = wallpaper.settings.transitionStep;
              defaultText = lib.literalExpression "config.homeModules.awww-random.settings.transitionStep";
              description = "How much nearer its new color a pixel comes each frame.";
            };
          };
        };

        log.level = lib.mkOption {
          type = lib.types.str;
          default = "info";
          example = "audio=debug,tray=trace";
          description = "What island logs: a level (error, warn, info, debug, trace) or per module or feature like audio=debug. Follow it with `island logs`, and change it until island restarts with `island logs level`.";
        };

        features = {
          battery = {
            notify = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Whether to show desktop notifications when connected devices reach low or critical battery levels.";
            };

            low = lib.mkOption {
              type = lib.types.ints.between 1 100;
              default = 20;
              description = "Battery percentage threshold for low battery warnings.";
            };

            critical = lib.mkOption {
              type = lib.types.ints.between 1 100;
              default = 10;
              description = "Battery percentage threshold for critical battery alerts.";
            };
          };

          disk = {
            paths = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ ];
              description = "Mount points watched for free space; empty watches every mounted disk except /boot.";
            };
            lowGib = lib.mkOption {
              type = lib.types.numbers.nonnegative;
              default = 10;
              description = "Below this much free space, in GiB, the disk droplet shows.";
            };
          };

          idle = {
            enable = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Whether island minds the session going idle, in place of hypridle, and answers apps asking the screen to stay awake.";
            };
            screensaver = lib.mkOption {
              type = lib.types.ints.unsigned;
              default = 600;
              description = "Seconds without a key or movement before the screensaver plays; 0 leaves it out.";
            };
            lock = lib.mkOption {
              type = lib.types.ints.unsigned;
              default = 900;
              description = "Seconds without a key or movement before the screen locks; 0 leaves it out.";
            };
            screensOff = lib.mkOption {
              type = lib.types.ints.unsigned;
              default = 1200;
              description = "Seconds without a key or movement before the screens turn off; 0 leaves it out.";
            };
            suspend = lib.mkOption {
              type = lib.types.ints.unsigned;
              default = 1800;
              description = "Seconds without a key or movement before the machine suspends; 0 leaves it out.";
            };
            grace = lib.mkOption {
              type = lib.types.numbers.nonnegative;
              default = 3;
              description = "Seconds after the idle lock in which any key or movement unlocks again.";
            };
          };

          visualizer.glow = lib.mkOption {
            type = lib.types.numbers.between 0 1;
            default = 0.5;
            description = "Strength of the music glow behind the bar while media plays; 0 turns it off.";
          };

          workspaces.specialColors = lib.mkOption {
            type = lib.types.attrsOf namedColor;
            default = { };
            example = {
              special = "mauve";
              music = "peach";
            };
            description = "Color of each special workspace or scratchpad, by its name, along the island's top edge and for its name while it is open; one left out takes a color picked from its name. The workspaces widget shows the open one's name.";
          };

          system.storage = {
            partitions = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ ];
              example = [
                "/"
                "/home"
              ];
              description = "Mount points the System panel's Storage tile shows, in this order; empty shows every mounted partition not in hiddenPartitions.";
            };
            hiddenPartitions = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ "/boot" ];
              description = "Mount points the Storage tile leaves out when partitions is empty.";
            };
          };

          network = {
            latencyTarget = lib.mkOption {
              type = lib.types.str;
              default = "1.1.1.1";
              description = "IPv4 address on the internet the Network panel times pings to, besides the gateway. Pings go out only while the panel is open.";
            };
            dnsProbe = lib.mkOption {
              type = lib.types.str;
              default = "example.com";
              description = "Name whose lookup the Network panel times against the connection's DNS server, now and then while the panel is open.";
            };
          };

          session = {
            actions = lib.mkOption {
              type = lib.types.listOf (lib.types.enum sessionActions);
              default = [
                "lock"
                "logout"
                "suspend"
                "reboot"
                "shutdown"
              ];
              description = "Buttons in the Session panel, in order.";
            };
            confirm = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Whether logout, reboot and shutdown from the Session panel need a second click. `island ctl session` never asks.";
            };
            commands = lib.genAttrs sessionActions (
              action:
              lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [ ];
                description = "Command (argv) run for ${action} instead of asking logind, or, for logout, instead of exiting the compositor; logout, reboot and shutdown run it only once every app has closed. Empty does the usual.";
              }
            );
          };

          ai = {
            sources = lib.mkOption {
              type = lib.types.listOf (lib.types.enum aiSources);
              default = aiSources;
              description = ''
                AI usage harnesses, in overview and tooltip order. Each harness has its own
                account tiles, refresh status and issues. Accounts without quotas or saved
                reset credits are hidden, along with harnesses that have no visible accounts;
                accounts that do not expose usage are omitted, not treated as refresh errors.
                Actual refresh and credential failures remain available as diagnostics.
                agy runs `agy usage --json` from PATH;
                codex queries `codex app-server --listen stdio://` for ChatGPT subscription quotas;
                claude reads Claude Code's existing
                OAuth login without renewing or modifying it. Successful Claude reports are
                saved per account and organization in Island's encrypted database, without
                credentials. A matching local identity restores the last report on startup;
                environment-token logins need an online profile lookup to establish identity.
                Restored reports are marked cached until verified, or stale after a failed
                refresh, with their original fetch time. Passed reset times remain unverified;
                cached data never implies a quota reset or generates usage alerts.
                Expired-login warnings are logged once until the failure changes or clears.
                Credential renewal is picked up on the next poll or `island ctl ai refresh`.
                Empty disables collection.
              '';
            };
            refreshMinutes = lib.mkOption {
              type = lib.types.ints.between 1 60;
              default = 5;
              description = "Minutes between AI quota refreshes.";
            };
            alerts = {
              highUsageThreshold = lib.mkOption {
                type = lib.types.numbers.between 50 99;
                default = 75;
                description = "Quota percentage at which healthy usage becomes a high-usage alert.";
              };
              paceAlerts = lib.mkOption {
                type = lib.types.bool;
                default = true;
                description = "Warn when the current usage rate would exhaust a quota before its reset.";
              };
              notifications = lib.mkOption {
                type = lib.types.bool;
                default = true;
                description = "Notify when AI quotas become high, exhausted or available again.";
              };
            };
            mascot = lib.mkOption {
              type = lib.types.enum [
                "off"
                "calm"
                "lively"
              ];
              default = "calm";
              description = "Jelly, the Claude Code mascot in the AI widget, panel and pop-ups. Calm blinks and looks about and hops when something changes; lively also breathes and bounces while Claude works, which keeps island drawing frames.";
            };
            widget.display = lib.mkOption {
              type = lib.types.enum [
                "worst"
                "providers"
              ];
              default = "worst";
              description = "Show the most urgent quota alert or each provider's headline usage in the AI bar widget. Each badge uses the provider icon of the account supplying its quota or countdown.";
            };
            widget.showBadge = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Show the reset countdown or usage badge in the AI widget's worst-alert mode.";
            };
            sessions.enable = lib.mkOption {
              type = lib.types.bool;
              default = true;
              description = "Follow Claude Code sessions through their hooks and answer their permission requests and questions from island.";
            };
            sessions.answerSeconds = lib.mkOption {
              type = lib.types.ints.between 5 3600;
              default = 60;
              description = "Seconds a request waits for an answer in island before it goes back to the terminal. Keep it below the hook's own timeout.";
            };
            chat = {
              model = lib.mkOption {
                type = lib.types.enum [
                  "haiku"
                  "sonnet"
                  "opus"
                  "hydrogen"
                  "helium"
                  "carbon"
                  "neon"
                  "agy-sonnet"
                  "agy-opus"
                ];
                default = "haiku";
                description = "Model a new chat starts with.";
              };
              wordSuggestions = lib.mkOption {
                type = lib.types.bool;
                default = false;
                description = ''
                  Let Haiku word the chat's suggestions. Opening an empty chat then sends Claude the
                  focused window's title, the page or file it names, and the newest notification's app
                  and summary. Off, the suggestions are worded locally.
                '';
              };
            };
            claude = {
              command = lib.mkOption {
                type = lib.types.str;
                default =
                  if config.programs.claude-code.enable then
                    lib.getExe config.programs.claude-code.package
                  else
                    "claude";
                defaultText = lib.literalExpression ''lib.getExe config.programs.claude-code.package, or "claude" without programs.claude-code'';
                description = "Claude Code command the chat runs, by name on the PATH or as a full path.";
              };
              disabledLimits = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [ ];
                example = [ "five_hour" ];
                description = "Claude Code OAuth window IDs (such as `five_hour` and `seven_day`) excluded from the overview, widget, tooltip and notifications.";
              };
              permissions = {
                tools = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [
                    "WebSearch"
                    "WebFetch"
                    "AskUserQuestion"
                  ];
                  description = "Built-in tools available to Claude Code chat via --tools. Without AskUserQuestion it cannot ask questions as a form. An empty list passes --tools \"\" to disable all built-in tools; \"default\" enables Claude Code's default set.";
                };
                allow = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [
                    "WebSearch"
                    "WebFetch"
                  ];
                  description = "Rules passed to Claude Code's --allowedTools (for example \"Read\" or \"Bash(git *)\").";
                };
                deny = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [ ];
                  description = "Rules passed to Claude Code's --disallowedTools (for example \"Write\" or \"Bash(rm *)\").";
                };
              };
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
            agy = {
              command = lib.mkOption {
                type = lib.types.str;
                default =
                  if config.programs.antigravity-cli.enable or false then
                    lib.getExe config.programs.antigravity-cli.package
                  else
                    "agy";
                defaultText = lib.literalExpression ''lib.getExe config.programs.antigravity-cli.package, or "agy" without programs.antigravity-cli'';
                description = "Antigravity CLI command used for usage and chat, by name on the PATH or as a full path.";
              };
              disabledLimits = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [ ];
                example = [
                  "3p-weekly"
                  "3p-5h"
                ];
                description = "Antigravity bucket IDs from `agy usage --json` excluded from the overview, widget, tooltip and notifications.";
              };
              permissions = {
                mode = lib.mkOption {
                  type = lib.types.enum [
                    "request-review"
                    "proceed-in-sandbox"
                    "always-proceed"
                    "strict"
                  ];
                  default = "request-review";
                  description = "Tool permission preset passed as toolPermission in agy --settings.";
                };
                allow = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [ "read_url(*)" ];
                  description = "Rules passed as permissions.allow in agy --settings.";
                };
                ask = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [ ];
                  description = "Rules passed as permissions.ask in agy --settings.";
                };
                deny = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [
                    "command(*)"
                    "write_file(*)"
                    "read_file(*)"
                    "mcp(*)"
                    "execute_url(*)"
                    "download_url(*)"
                  ];
                  description = "Rules passed as permissions.deny in agy --settings.";
                };
              };
            };
            codex = {
              command = lib.mkOption {
                type = lib.types.str;
                default =
                  if config.programs.codex.enable or false then lib.getExe config.programs.codex.package else "codex";
                defaultText = lib.literalExpression ''lib.getExe config.programs.codex.package, or "codex" without programs.codex'';
                description = "Codex CLI command used for usage collection, by name on the PATH or as a full path.";
              };
              disabledLimits = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [ ];
                example = [ "five_hour" ];
                description = "Codex quota window IDs (such as `five_hour`, `seven_day`, or `<limit_id>:five_hour`) excluded from the overview, widget, tooltip and notifications.";
              };
            };
          };

          launcher.terminal = lib.mkOption {
            type = lib.types.nonEmptyListOf lib.types.str;
            default = [ "xdg-terminal-exec" ];
            example = [
              "foot"
              "-e"
            ];
            description = ''
              Terminal command (argv) prepended to desktop entries with Terminal=true.
              Arguments are kept verbatim, without shell parsing; ordinary apps are unchanged.
              The equivalent island TOML is:
              ```toml
              [features.launcher]
              terminal = ["foot", "-e"]
              ```
            '';
          };

          whichKey.menus = lib.mkOption {
            type = lib.types.attrsOf (lib.types.nonEmptyListOf whichKeyEntry);
            default = { };
            example = lib.literalExpression ''
              {
                browser = [
                  { key = "h"; desc = "Helium"; cmd = "helium"; }
                  { key = "z"; desc = "Zen"; cmd = "zen"; }
                ];
              }
            '';
            description = ''
              Which-key menus, opened from the bar with `island ctl open which-key NAME`;
              without a name it opens the menu called default. Press an entry's key to run its
              command or open its submenu, Backspace to go back and Esc to close.
            '';
          };

          clipboard = {
            history = {
              maxEntries = lib.mkOption {
                type = lib.types.ints.positive;
                default = 200;
                description = "Clipboard history entries kept, most recently used first.";
              };
              maxTotalMb = lib.mkOption {
                type = lib.types.ints.positive;
                default = 256;
                description = "Megabytes the whole clipboard history may take.";
              };
              maxItemMb = lib.mkOption {
                type = lib.types.ints.positive;
                default = 32;
                description = "Copies larger than this many megabytes are not kept.";
              };
              images = lib.mkOption {
                type = lib.types.bool;
                default = true;
                description = "Keep copied pictures as well as text and files.";
              };
            };
            persist = lib.mkOption {
              type = lib.types.bool;
              default = false;
              description = ''
                Put the newest entry back on the clipboard when it empties, such as when the app that
                copied something quits. A password manager clearing a secret looks the same, so a
                secret copied without the x-kde-passwordManagerHint type, as pass, gopass and
                Bitwarden do, comes straight back.
              '';
            };
            paste = {
              keys = lib.mkOption {
                type = lib.types.str;
                default = "ctrl+v";
                description = "Keys pressed in the focused window to paste a picked entry; modifiers ctrl, shift, alt, super and a letter or insert. Empty only puts the entry on the clipboard.";
              };
              terminalKeys = lib.mkOption {
                type = lib.types.str;
                default = "ctrl+shift+v";
                description = "Keys pressed instead of paste.keys when the focused window is one of paste.terminals.";
              };
              terminals = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [
                  "com.mitchellh.ghostty"
                  "dev.rockorager.monstar"
                  "kitty"
                  "foot"
                  "footclient"
                  "Alacritty"
                  "org.wezfurlong.wezterm"
                  "org.gnome.Ptyxis"
                  "org.gnome.Console"
                  "org.kde.konsole"
                  "xterm"
                ];
                description = "Window classes of terminals, which paste with terminalKeys.";
              };
            };
          };

          notifications = {
            privacy = {
              private = lib.mkOption {
                type = lib.types.bool;
                default = false;
                description = "Hide notification contents by default.";
              };
              privateApps = lib.mkOption {
                type = lib.types.listOf lib.types.str;
                default = [ ];
                example = [ "Signal" ];
                description = "Apps whose notification contents are always hidden.";
              };
              hideOnLock = lib.mkOption {
                type = lib.types.bool;
                default = true;
                description = "Hide notification contents while the session is locked.";
              };
            };
            historyDays = lib.mkOption {
              type = lib.types.ints.positive;
              default = 7;
              description = "How many days the notification history, the panel's Earlier view, keeps notifications.";
            };
            timeoutSeconds = lib.mkOption {
              type = lib.types.ints.positive;
              default = 5;
              description = "Seconds a pop-up shows when its app does not say how long, plus one for each line of text after the first.";
            };
            chime = {
              sound = lib.mkOption {
                type = lib.types.enum [
                  "rise"
                  "glass"
                  "wood"
                  "drop"
                  "settle"
                  "off"
                ];
                default = "rise";
                description = "Sound a new notification makes. `island ctl chime` picks another until island restarts.";
              };
              volume = lib.mkOption {
                type = lib.types.ints.between 0 100;
                default = 100;
                description = "Volume of the chime, in percent.";
              };
            };
          };

          calendar = {
            enable = unset lib.types.bool "Calendar events in the clock panel.";
            syncSeconds = lib.mkOption {
              type = lib.types.nullOr (lib.types.ints.between 60 86400);
              default = null;
              description = "How often, in seconds, calendars are fetched. Unset, every 15 minutes, or less often for one that asks for it, down to once a day.";
            };
            allowAdding = unset lib.types.bool "Whether calendars can be added in the panel; false takes them from calendars only.";
            addresses = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ ];
              example = [ "alex@example.com" ];
              description = "Your own email addresses, to find your reply among an event's guests.";
            };
            maps = lib.mkOption {
              type = lib.types.nullOr (
                lib.types.enum [
                  "openstreetmap"
                  "google"
                ]
              );
              default = null;
              description = "Where an event's Maps button opens its place. Unset, OpenStreetMap.";
            };
            weekStart = unset (lib.types.enum [
              "monday"
              "tuesday"
              "wednesday"
              "thursday"
              "friday"
              "saturday"
              "sunday"
            ]) "The day weeks start on in the month.";
            calendars = lib.mkOption {
              type = lib.types.listOf calendarEntry;
              default = [ ];
              description = "Calendars read from ICS links, each link kept in a file, or from files on this machine.";
            };
            holidays = {
              enable = unset lib.types.bool "Whether holidays show.";
              language = unset (lib.types.enum [
                "native"
                "english"
              ]) "What holidays are called in: the country's own language or English.";
              colorDate = unset lib.types.bool "Whether the date in the bar takes the holiday color on a day off.";
              allowAdding = lib.mkOption {
                type = lib.types.nullOr lib.types.bool;
                default = null;
                description = "Whether countries can be added in the panel; false takes them from countries only. Unset, as calendar.allowAdding.";
              };
              countries = lib.mkOption {
                type = lib.types.listOf holidayCountry;
                default = [ ];
                example = [
                  { country = "SE"; }
                  {
                    country = "DE";
                    region = "BY";
                    color = "sapphire";
                  }
                ];
                description = "Countries whose holidays show. The first one's days off are colored in the month.";
              };
            };
            reminders = reminderOptions "Unset, island's default applies, and the panel can change it where it offers a control for it.";
            snooze = lib.mkOption {
              type = lib.types.nullOr (lib.types.listOf (lib.types.strMatching "[1-9][0-9]*[mhdw]"));
              default = null;
              example = [
                "10m"
                "1h"
              ];
              description = "How long a reminder can be snoozed for, each a button on it; [ ] for none. Unset, 5 minutes.";
            };
            tooltip.nextEvent = unset lib.types.bool "Whether the clock's tooltip names the event under way or the next one.";
            dashboard = {
              enable = unset lib.types.bool "Whether the dashboard shows an Upcoming card.";
              days = unset lib.types.ints.positive "How many days ahead the Upcoming card looks.";
              maxEvents = unset lib.types.ints.positive "How many events the Upcoming card shows at most.";
            };
          };

          gotify = {
            enable = lib.mkEnableOption "receiving Gotify messages in island";
            url = lib.mkOption {
              type = lib.types.str;
              example = "wss://gotify.example.com";
              description = "Gotify server URL.";
            };
            tokenFile = lib.mkOption {
              type = lib.types.path;
              example = "/run/secrets/gotify-token";
              description = "Path to a file containing the Gotify auth token.";
            };
            minPriority = lib.mkOption {
              type = lib.types.int;
              default = 0;
              description = "Minimum message priority to display.";
            };
            autoDelete = lib.mkOption {
              type = lib.types.bool;
              default = false;
              description = "Delete messages from the server after displaying them.";
            };
            syncSeconds = lib.mkOption {
              type = lib.types.ints.unsigned;
              default = 120;
              description = "How often, in seconds, island asks the server which messages it still has, so ones deleted elsewhere disappear; 0 never.";
            };
          };
        };
      };

      config = lib.mkIf cfg.enable {
        assertions = [
          {
            assertion = cfg.features.battery.critical < cfg.features.battery.low;
            message = "homeModules.island.features.battery.critical must be below low.";
          }
        ]
        ++ lib.concatMap (entry: [
          {
            assertion = (entry.urlFile == null) != (entry.path == null);
            message = "The island calendar ${entry.name} needs either urlFile or path.";
          }
          {
            assertion = (entry.username == null) == (entry.passwordFile == null);
            message = "The island calendar ${entry.name} needs both username and passwordFile, or neither.";
          }
          {
            assertion = entry.passwordFile == null || entry.tokenFile == null;
            message = "The island calendar ${entry.name} can have passwordFile or tokenFile, not both.";
          }
          {
            assertion = entry.path == null || (entry.passwordFile == null && entry.tokenFile == null);
            message = "The island calendar ${entry.name} is on this machine, so it takes no passwordFile or tokenFile.";
          }
        ]) calendar.calendars;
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
