{ inputs, ... }:
{
  flake.modules.nixos.gaming =
    { pkgs, ... }:
    let
      systemctl = "${pkgs.systemd}/bin/systemctl";
      setSystemCpus = cpus: "${systemctl} set-property --runtime system.slice AllowedCPUs=${cpus}";
      reservedSystemCpus = "8-15,24-31";
      allCpus = "0-31";

      gamemodeHook =
        {
          name,
          verb,
          cpus,
          title,
          success,
          failure,
        }:
        "${pkgs.writeShellScript name ''
          id_file="$XDG_RUNTIME_DIR/gamemode-notification-id"

          notify() {
            local replace=()
            local id
            if [[ -r $id_file ]] && read -r id < "$id_file" && [[ $id =~ ^[0-9]+$ ]]; then
              replace=(--replace-id="$id")
            fi
            ${pkgs.libnotify}/bin/notify-send \
              --app-name=GameMode \
              --icon=applications-games \
              --print-id \
              "''${replace[@]}" \
              "$@" > "$id_file"
          }

          system_cpus_are() {
            local current
            for _ in {1..10}; do
              read -r current < /sys/fs/cgroup/system.slice/cpuset.cpus.effective
              [[ $current == "$1" ]] && return 0
              ${pkgs.coreutils}/bin/sleep 0.1
            done
            return 1
          }

          if ${systemctl} ${verb} game-cores.service && system_cpus_are ${cpus}; then
            notify --transient --expire-time=3000 --hint=boolean:suppress-sound:true \
              "${title}" "${success}"
          else
            notify --expire-time=10000 "${title}, with a problem" "${failure}"
          fi
        ''}";
    in
    {
      imports = [
        inputs.steam-config-nix.nixosModules.default
      ];

      environment = {
        etc."mesa-pinned/radeon_icd.x86_64.json".source = "${
          inputs.nixpkgs-mesa.legacyPackages.${pkgs.stdenv.hostPlatform.system}.mesa
        }/share/vulkan/icd.d/radeon_icd.x86_64.json";
        sessionVariables = {
          STEAM_EXTRA_COMPAT_TOOLS_PATHS = "$HOME/.steam/root/compatibilitytools.d";
        };
        systemPackages = with pkgs; [
          winetricks
          wineWow64Packages.waylandFull
          protontricks
          vulkan-tools
          lsfg-vk
          lsfg-vk-ui
          protonplus
          faugus-launcher
          me3
          wowup-cf
        ];
      };

      services = {
        lact.enable = true;
        scx-loader = {
          enable = true;
          config.default_sched = "scx_bpfland";
        };
      };

      systemd.services.game-cores = {
        description = "Keep system services off the X3D cache cores";
        serviceConfig = {
          Type = "oneshot";
          RemainAfterExit = true;
          ExecStart = setSystemCpus reservedSystemCpus;
          ExecStop = setSystemCpus allCpus;
        };
      };

      security.polkit.extraConfig = ''
        polkit.addRule(function(action, subject) {
          if (action.id == "org.freedesktop.systemd1.manage-units" &&
              action.lookup("unit") == "game-cores.service" &&
              subject.isInGroup("gamemode")) {
            return polkit.Result.YES;
          }
        });
      '';

      programs = {
        gamemode = {
          enable = true;
          enableRenice = true;
          settings = {
            custom = {
              start = gamemodeHook {
                name = "gamemode-start";
                verb = "start";
                cpus = reservedSystemCpus;
                title = "Game mode on";
                success = "X3D cores reserved for your game";
                failure = "Couldn't reserve the X3D cores";
              };
              end = gamemodeHook {
                name = "gamemode-end";
                verb = "stop";
                cpus = allCpus;
                title = "Game mode off";
                success = "All cores available again";
                failure = "System services are still limited to half the cores";
              };
            };
          };
        };
        gamescope = {
          enable = true;
          capSysNice = false;
          env = { };
          args = [
            "-W 2560"
            "-H 1440"
            "-r 240"
            "--backend wayland"
            "--expose-wayland"
            "--adaptive-sync"
            "-f"
            "--mangoapp"
          ];
        };
        steam = {
          enable = true;
          extest.enable = true;
          package = pkgs.steam.override {
            extraEnv = {
              MANGOHUD = 1;
              MESA_GLSL_CACHE_MAX_SIZE = "16G";
              WINE_CPU_TOPOLOGY = "16:0,1,2,3,4,5,6,7,16,17,18,19,20,21,22,23"; # Ryzen 9 9950X3D
              PROTON_USE_NTSYNC = 1;
              PROTON_USE_WOW64 = 1;
              PROTON_ENABLE_WAYLAND = 1;
              LOW_LATENCY_LAYER = 1;
              PROTON_DISCORD_BRIDGE = 1;
              PROTON_MLFG_UPGRADE = 1;
              TZ = "CET-1CEST,M3.5.0,M10.5.0";
              # PROTON_USE_OPTISCALER = 1;
              # PROTON_OPTISCALER_NAME=<name.dll> to control the DLL that should be injected. Three names are supported for PROTON_OPTISCALER_NAME, dxgi.dll, d3d12.dll and dbghelp.dll and defaults to dxgi.dll unless explictly set.
            };
          };
          remotePlay.openFirewall = true;
          localNetworkGameTransfers.openFirewall = true;
          protontricks.enable = true;
          config =
            let
              defaultCompatTool = "Proton-GE Latest";
              gamemode = "${pkgs.gamemode}/bin/gamemoderun";
            in
            {
              enable = true;
              onSteamRunning = "close";
              inherit defaultCompatTool;
              apps = {
                "1245620" = {
                  name = "eldenring";
                  compatTool = defaultCompatTool;
                  wrappers = [ ];
                  env = {
                    PROTON_USE_WOW64 = 0;
                    PROTON_ENABLE_WAYLAND = 0;
                    LSFG_PROCESS = "Default";
                  };
                };
                "3156770" = {
                  name = "witchfire";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = {
                    LSFG_PROCESS = "Default";
                  };
                };
                "2694490" = {
                  name = "poe2";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
                "1361210" = {
                  name = "darktide";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
                "1285190" = {
                  name = "borderlands4";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
                "2352620" = {
                  name = "fellowship";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = {
                    PROTON_USE_WOW64 = 0;
                    PROTON_ENABLE_WAYLAND = 0;
                  };
                  args = [ "-dx11" ];
                };
                "3321460" = {
                  name = "crimson-desert";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
                "881020" = {
                  name = "granblue";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
                "2186680" = {
                  name = "rogue-trader";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = {
                    LSFG_PROCESS = "Default";
                  };
                };
                "814380" = {
                  name = "sekiro";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = {
                    LSFG_PROCESS = "Default";
                  };
                };
                "3513350" = {
                  name = "wuwa";
                  compatTool = defaultCompatTool;
                  wrappers = [ gamemode ];
                  env = { };
                };
              };
            };
        };
      };
    };
}
