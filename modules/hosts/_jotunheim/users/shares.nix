{
  flake.modules.nixos.jotunheim =
    { config, pkgs, ... }:
    let
      createShareFolder = pkgs.writeShellApplication {
        name = "create-share-folder";
        runtimeInputs = [
          config.boot.zfs.package
          pkgs.coreutils
          pkgs.util-linux
        ];
        text = ''
          user=$1
          dataset=tank/shares/$user
          exec 9>/run/create-share-folder.lock
          flock 9
          if ! zfs list -H -o name "$dataset" >/dev/null 2>&1; then
            zfs create "$dataset"
            chown "$user:$user" "/mnt/tank/shares/$user"
            chmod 0700 "/mnt/tank/shares/$user"
          fi
        '';
      };

      shareUser = name: uid: {
        isNormalUser = true;
        createHome = false;
        home = "/var/empty";
        shell = "${pkgs.shadow}/bin/nologin";
        group = name;
        inherit uid;
      };
    in
    {
      users = {
        users = {
          krezh = {
            uid = 1000;
            extraGroups = [ "krezh" ];
          };
          share1 = shareUser "share1" 1001;
          share2 = shareUser "share2" 1002;
        };
        groups = {
          krezh.gid = 1000;
          share1.gid = 1001;
          share2.gid = 1002;
        };
      };

      sops.secrets."samba/usernameMap".sopsFile = ../secrets.sops.yaml;

      services.samba.settings = {
        global."username map" = config.sops.secrets."samba/usernameMap".path;
        shares = {
          "path" = "/mnt/tank/shares/%u";
          "browseable" = "yes";
          "read only" = "no";
          "comment" = "";
          "root preexec" = "${pkgs.lib.getExe createShareFolder} %u";
          "root preexec close" = "yes";
        };
      };
    };
}
