{
  flake.modules.homeManager.modules =
    {
      config,
      pkgs,
      lib,
      ...
    }:
    let
      cfg = config.homeModules.kopia;
      configFile = "${config.xdg.configHome}/kopia/repository.config";
      defaultPasswordFile = "${config.xdg.configHome}/kopia/repository.password";
      repositoryPath = "${config.xdg.dataHome}/kopia-repository";

      mkBackupService =
        name: backup:
        let
          configJson = mkBackupConfigJson name backup;
          inherit (cfg.repository) passwordFile;
        in
        {
          Unit = {
            Description = "Kopia backup: ${name}";
            After = [ "kopia-init.service" ];
            Requires = [ "kopia-init.service" ];
            OnFailure = [ "kopia-failure@%N.service" ];
          };
          Service = {
            Type = "oneshot";
            ExecStart = "${pkgs.writeShellScript "kopia-backup" (builtins.readFile ./scripts/backup.sh)} ${name} ${configFile} ${passwordFile} ${configJson} ${cfg.repository.path} ${lib.boolToString cfg.repository.requireMountPoint} ${cfg.notificationIcon}";
            Environment = [ "KOPIA_CHECK_FOR_UPDATES=false" ];
          };
        };

      mkBackupConfigJson =
        name: backup:
        let
          json = builtins.toJSON {
            inherit name;
            inherit (backup)
              paths
              exclude
              compression
              retentionPolicy
              ;
          };
        in
        pkgs.writeTextFile {
          name = "kopia-backup-${name}-config.json";
          text = json;
        };

      mkKeepOption =
        kind:
        lib.mkOption {
          type = lib.types.nullOr lib.types.ints.unsigned;
          default = null;
          description = "Number of ${kind} snapshots to keep. Inherited from the repository's global policy when null. Kopia keeps every snapshot if all keep options are 0.";
        };

      mkBackupTimer = name: backup: {
        Unit = {
          Description = "Timer for Kopia backup: ${name}";
        };
        Timer = {
          OnCalendar = backup.schedule;
          Persistent = true;
          RandomizedDelaySec = backup.jitter;
        };
        Install.WantedBy = [ "timers.target" ];
      };
    in
    {
      options.homeModules.kopia = {
        enable = lib.mkEnableOption "kopia backup service";

        repository = {
          type = lib.mkOption {
            type = lib.types.enum [ "filesystem" ];
            default = "filesystem";
            description = "Repository type for Kopia backups";
          };

          path = lib.mkOption {
            type = lib.types.str;
            default = repositoryPath;
            description = "Path to repository";
          };

          passwordFile = lib.mkOption {
            type = lib.types.path;
            default = defaultPasswordFile;
            description = "Path to repository password file";
          };

          requireMountPoint = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Require that the repository path is a mount point. Prevents backups to local filesystem if NFS/SMB mount fails.";
          };
        };

        backups = lib.mkOption {
          type = lib.types.attrsOf (
            lib.types.submodule {
              options = {
                paths = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  description = "List of paths to backup";
                };

                schedule = lib.mkOption {
                  type = lib.types.str;
                  default = "daily";
                  description = "Backup schedule (systemd timer format)";
                };

                exclude = lib.mkOption {
                  type = lib.types.listOf lib.types.str;
                  default = [
                    "**/*.tmp"
                    "**/*.log"
                    "**/Trash/**"
                  ];
                  description = "List of patterns to exclude from backup";
                };

                compression = lib.mkOption {
                  type = lib.types.enum [
                    "none"
                    "gzip"
                    "gzip-best-compression"
                    "gzip-best-speed"
                    "lz4"
                    "zstd"
                    "zstd-best-compression"
                    "zstd-better-compression"
                    "zstd-fastest"
                  ];
                  default = "zstd";
                  description = "Compression algorithm to use";
                };

                jitter = lib.mkOption {
                  type = lib.types.str;
                  default = "15m";
                  description = "Randomized delay to avoid all backups running at the same time";
                };

                retentionPolicy = {
                  keepDaily = mkKeepOption "daily";
                  keepWeekly = mkKeepOption "weekly";
                  keepMonthly = mkKeepOption "monthly";
                  keepAnnual = mkKeepOption "annual";
                  keepHourly = mkKeepOption "hourly";
                  keepLatest = mkKeepOption "latest";

                  ignoreIdenticalSnapshots = lib.mkOption {
                    type = lib.types.nullOr lib.types.bool;
                    default = null;
                    description = "Ignore identical snapshots. Inherited from the repository's global policy when null.";
                  };
                };
              };
            }
          );
          default = { };
          description = "Backup configurations";
        };

        maintenance = {
          enable = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Enable repository maintenance. Only works if this user and host own maintenance for the repository.";
          };

          schedule = lib.mkOption {
            type = lib.types.str;
            default = "weekly";
            description = "Maintenance schedule (systemd timer format)";
          };

          jitter = lib.mkOption {
            type = lib.types.str;
            default = "1h";
            description = "Randomized delay for maintenance to avoid resource conflicts";
          };
        };

        gui = {
          enable = lib.mkOption {
            type = lib.types.bool;
            default = false;
            description = "Enable Kopia desktop GUI";
          };
        };

        notificationIcon = lib.mkOption {
          type = lib.types.path;
          default = ./icons/kopia.svg;
          description = "Icon to use for Kopia notifications";
        };
      };

      config = lib.mkIf cfg.enable {
        home.packages = [
          pkgs.kopia
          pkgs.kopia-manager
          pkgs.jq
        ]
        ++ lib.optionals cfg.gui.enable [ pkgs.kopia-ui ];

        xdg.configFile."kopia/backups.json".text = builtins.toJSON (
          lib.mapAttrsToList (name: backup: {
            inherit name;
            inherit (backup) paths;
          }) cfg.backups
        );

        home.sessionVariables = {
          KM_BACKUPS_FILE = "${config.xdg.configHome}/kopia/backups.json";
          KM_CONFIG_FILE = configFile;
          KM_PASSWORD_FILE = cfg.repository.passwordFile;
        };

        xdg.dataFile."icons/hicolor/scalable/apps/kopia.svg".source = cfg.notificationIcon;

        systemd.user.services = {
          "kopia-failure@" = {
            Unit.Description = "Notify about failed Kopia unit: %i";
            Service = {
              Type = "oneshot";
              ExecStart = "${pkgs.writeShellScript "kopia-notify-failure" (builtins.readFile ./scripts/notify-failure.sh)} ${cfg.notificationIcon} %i";
            };
          };
          kopia-init = {
            Unit = {
              Description = "Initialize Kopia repository";
              After = [ "graphical-session.target" ] ++ lib.optional (config ? sops) "sops-nix.service";
              Wants = lib.optional (config ? sops) "sops-nix.service";
            };
            Service = {
              Type = "oneshot";
              RemainAfterExit = true;
              ExecStart = "${pkgs.writeShellScript "kopia-init" (builtins.readFile ./scripts/init-repository.sh)} ${cfg.repository.type} ${cfg.repository.path} ${configFile} ${cfg.repository.passwordFile} ${lib.boolToString cfg.repository.requireMountPoint}";
              Environment = "KOPIA_CHECK_FOR_UPDATES=false";
            };
            Install.WantedBy = [ "default.target" ];
          };
          kopia-maintenance = lib.mkIf cfg.maintenance.enable {
            Unit = {
              Description = "Kopia repository maintenance";
              After = [ "kopia-init.service" ];
              Requires = [ "kopia-init.service" ];
              OnFailure = [ "kopia-failure@%N.service" ];
            };
            Service = {
              Type = "oneshot";
              ExecStart = "${pkgs.writeShellScript "kopia-maintenance" (builtins.readFile ./scripts/maintenance.sh)} ${configFile} ${cfg.repository.passwordFile}";
              Environment = "KOPIA_CHECK_FOR_UPDATES=false";
            };
          };
        }
        // lib.mapAttrs' (
          name: backup: lib.nameValuePair "kopia-backup-${name}" (mkBackupService name backup)
        ) cfg.backups;

        systemd.user.timers = {
          kopia-maintenance = lib.mkIf cfg.maintenance.enable {
            Unit = {
              Description = "Timer for Kopia repository maintenance";
            };
            Timer = {
              OnCalendar = cfg.maintenance.schedule;
              Persistent = true;
              RandomizedDelaySec = cfg.maintenance.jitter;
            };
            Install.WantedBy = [ "timers.target" ];
          };
        }
        // lib.mapAttrs' (
          name: backup: lib.nameValuePair "kopia-backup-${name}" (mkBackupTimer name backup)
        ) cfg.backups;
      };
    };
}
