{
  flake.modules.nixos.jotunheim = {
    networking = {
      useDHCP = false;
      nameservers = [ "192.168.10.1" ];
    };

    services.resolved.enable = false;

    systemd.network = {
      enable = true;
      netdevs."10-bond1" = {
        netdevConfig = {
          Kind = "bond";
          Name = "bond1";
        };
        bondConfig = {
          Mode = "active-backup";
          MIIMonitorSec = "100ms";
          PrimaryReselectPolicy = "always";
        };
      };
      networks = {
        "20-bond1-primary" = {
          matchConfig.PermanentMACAddress = "b4:96:91:0e:59:22";
          networkConfig = {
            Bond = "bond1";
            PrimarySlave = true;
          };
        };
        "20-bond1-backup" = {
          matchConfig.PermanentMACAddress = "b4:96:91:0e:59:20";
          networkConfig.Bond = "bond1";
        };
        "30-bond1" = {
          matchConfig.Name = "bond1";
          address = [ "10.10.0.2/27" ];
        };
        "30-services" = {
          matchConfig.PermanentMACAddress = "a0:36:9f:75:17:5d";
          address = [ "192.168.20.2/24" ];
        };
        "30-servers" = {
          matchConfig.PermanentMACAddress = "a0:36:9f:75:17:5e";
          address = [ "192.168.10.19/24" ];
          gateway = [ "192.168.10.1" ];
        };
      };
    };
  };
}
