{
  flake.modules.nixos.jotunheim =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    let
      garageDir = "/mnt/tank/garage";
    in
    {
      sops = {
        secrets = {
          "garage/rpcSecret".sopsFile = ../secrets.sops.yaml;
          "garage/adminToken".sopsFile = ../secrets.sops.yaml;
        };
        templates = {
          "garage-env".content = ''
            GARAGE_RPC_SECRET=${config.sops.placeholder."garage/rpcSecret"}
            GARAGE_ADMIN_TOKEN=${config.sops.placeholder."garage/adminToken"}
          '';
          "garage-webui-env".content = ''
            API_ADMIN_KEY=${config.sops.placeholder."garage/adminToken"}
          '';
        };
      };

      users = {
        users.garage = {
          isSystemUser = true;
          group = "garage";
        };
        groups.garage = { };
      };

      services.garage = {
        enable = true;
        package = pkgs.garage_2;
        environmentFile = config.sops.templates."garage-env".path;
        settings = {
          metadata_dir = "${garageDir}/meta";
          data_dir = "${garageDir}/data";
          db_engine = "lmdb";
          replication_factor = 1;
          rpc_bind_addr = "127.0.0.1:3901";
          rpc_public_addr = "127.0.0.1:3901";
          s3_api = {
            s3_region = "garage";
            api_bind_addr = "127.0.0.1:3900";
          };
          admin.api_bind_addr = "127.0.0.1:3903";
        };
      };

      systemd.services.garage = {
        after = [ "zfs-mount.service" ];
        unitConfig.AssertPathIsMountPoint = garageDir;
        serviceConfig = {
          DynamicUser = false;
          User = "garage";
          Group = "garage";
          ReadWritePaths = lib.mkForce [ garageDir ];
          ExecStartPre = "+${pkgs.coreutils}/bin/install -d -m 0700 -o garage -g garage ${garageDir}/meta ${garageDir}/data";
          Restart = "on-failure";
        };
      };

      virtualisation.oci-containers.containers.garage-webui = {
        image = "docker.io/khairul169/garage-webui:1.1.0";
        extraOptions = [ "--network=host" ];
        environment = {
          PORT = "3909";
          API_BASE_URL = "http://127.0.0.1:3903";
          S3_ENDPOINT_URL = "http://127.0.0.1:3900";
          S3_REGION = "garage";
        };
        environmentFiles = [ config.sops.templates."garage-webui-env".path ];
        volumes = [ "${config.environment.etc."garage.toml".source}:/etc/garage.toml:ro" ];
      };

      services.nginx = {
        upstreams.garage_s3 = {
          servers."127.0.0.1:3900".max_fails = 0;
          extraConfig = ''
            keepalive 128;
            keepalive_requests 10000;
            keepalive_timeout 60s;
          '';
        };
        virtualHosts = {
          "s3.fast.plexuz.xyz" = {
            serverAliases = [ "s3.int.plexuz.xyz" ];
            useACMEHost = "int.plexuz.xyz";
            forceSSL = true;
            locations."/" = {
              proxyPass = "http://garage_s3";
              extraConfig = ''
                proxy_http_version 1.1;
                proxy_set_header Connection "";
                proxy_set_header Host $host;
                proxy_set_header X-Forwarded-Proto $scheme;
                proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
                proxy_set_header X-Real-IP $remote_addr;
                proxy_request_buffering off;
                proxy_buffering off;
                proxy_read_timeout 90s;
                proxy_send_timeout 90s;
                client_max_body_size 0;
              '';
            };
          };
          "garage.int.plexuz.xyz" = {
            useACMEHost = "int.plexuz.xyz";
            forceSSL = true;
            locations."/" = {
              proxyPass = "http://127.0.0.1:3909";
              proxyWebsockets = true;
              recommendedProxySettings = true;
              extraConfig = "client_max_body_size 0;";
            };
          };
        };
      };
    };
}
