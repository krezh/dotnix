{ inputs, ... }:
{
  flake.modules.nixos.jotunheim =
    {
      config,
      lib,
      pkgs,
      ...
    }:
    {
      imports = with inputs.self.modules.nixos; [
        system-common
        openssh
        krezh
      ];

      home-manager.users.root = {
        imports = with inputs.self.modules.homeManager; [
          system-common
        ];
      };

      networking.hostId = "1321fdc7";

      assertions = [
        {
          assertion = lib.versionAtLeast config.boot.zfs.package.version "2.4";
          message = "tank requires OpenZFS >= 2.4; refusing to build with an older ZFS.";
        }
      ];

      boot = {
        zfs = {
          forceImportRoot = false;
          extraPools = [ "tank" ];
        };
        # Boot configuration - GRUB with ZFS support
        loader.grub = {
          enable = true;
          efiSupport = true;
          efiInstallAsRemovable = true;
          zfsSupport = true;
          devices = lib.mkForce [ ];
          mirroredBoots = [
            {
              devices = [ "nodev" ];
              path = "/boot/efi";
            }
            {
              devices = [ "nodev" ];
              path = "/boot/efi-fallback";
            }
          ];
        };
        supportedFilesystems = [ "zfs" ];
      };

      services = {
        zfs = {
          autoScrub = {
            enable = true;
            pools = [
              "rpool" # OS pool
              "tank" # Data pool
            ];
          };
          trim.enable = true;
        };

        # SSH configuration
        openssh.settings = {
          PermitRootLogin = "prohibit-password";
          PasswordAuthentication = false;
        };

        # NFS server configuration
        nfs.server = {
          enable = true;
          statdPort = 4000;
          lockdPort = 4001;
          mountdPort = 4002;
          exports = ''
            /mnt/tank/ipxe *(sec=sys,rw,anonuid=0,anongid=0,all_squash,insecure,no_subtree_check)
            /mnt/tank/media 10.10.0.0/27(sec=sys,rw,anonuid=0,anongid=0,all_squash,insecure,no_subtree_check)
            /mnt/tank/k8s 10.10.0.0/27(sec=sys,rw,anonuid=0,anongid=0,all_squash,insecure,no_subtree_check)
            /mnt/tank/kopia *(sec=sys,rw,anonuid=0,anongid=0,all_squash,insecure,no_subtree_check)
          '';
        };

        # Samba configuration
        samba = {
          enable = true;
          openFirewall = true;
          settings = {
            global = {
              "workgroup" = "WORKGROUP";
              "server string" = "Jotunheim";
              "netbios name" = "JOTUNHEIM";
              "security" = "user";
              "guest account" = "nobody";
              "create mask" = "0664";
              "directory mask" = "0775";
              "local master" = "yes";
              "log level" = "1";
              "server smb encrypt" = "default";
            };
          };
        };

        samba-wsdd = {
          enable = true;
          openFirewall = true;
        };

        avahi = {
          enable = true;
          settings.publish = {
            disable-publishing = false;
            publish-addresses = true;
          };
          extraServiceFiles.smb = ''
            <?xml version="1.0" standalone='no'?>
            <!DOCTYPE service-group SYSTEM "avahi-service.dtd">
            <service-group>
              <name replace-wildcards="yes">%h</name>
              <service>
                <type>_smb._tcp</type>
                <port>445</port>
              </service>
            </service-group>
          '';
        };
      };

      users.users.root = {
        extraGroups = [ "sshusers" ];
        openssh.authorizedKeys.keys = [
          "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIANNodE0rg2XalK+tfsqfPwLdBRJIx15IjGwkr5Bud+W"
          "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEMe4X4oNA8PRUHrOk5RIrpxpzzcBvJyQa8PyaQj3BPp"
        ];
      };

      networking.firewall = {
        allowedTCPPorts = [
          111 # NFS
          2049 # NFS
          4000 # NFS
          4001 # NFS
          4002 # NFS
          445 # SMB
          139 # SMB
        ];
        allowedUDPPorts = [
          111 # NFS
          4000 # NFS
          4001 # NFS
          4002 # NFS
          137 # NetBIOS Name Service
          138 # NetBIOS Datagram Service
        ];
      };

      environment.systemPackages = with pkgs; [
        neovim
        htop
        iotop
        smartmontools
        zfs
      ];
    };
}
