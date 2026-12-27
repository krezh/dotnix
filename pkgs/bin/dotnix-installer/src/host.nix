user: c:
let
  cfg = c.config;
  sops = cfg.sops or null;
  u = cfg.users.users.${user} or null;
in
{
  kind = c.description or "";
  disks = builtins.mapAttrs (_: d: {
    inherit (d) device;
    partitions = builtins.mapAttrs (_: p: {
      size = toString (p.size or "");
      type = p.type or "";
      mountpoint = p.content.mountpoint or null;
    }) (d.content.partitions or { });
  }) (cfg.disko.devices.disk or { });
  secrets =
    if sops == null then [ ] else map (s: toString s.sopsFile) (builtins.attrValues sops.secrets);
  keyPaths = if sops == null then [ ] else map toString sops.age.sshKeyPaths;
  ageKeyFile = if sops == null || sops.age.keyFile == null then "" else toString sops.age.keyFile;
  home = if u == null then "" else u.home;
  uid = if u == null || u.uid == null then 1000 else u.uid;
  nixSource = builtins.concatStringsSep "" (
    map (m: m.what) (builtins.filter (m: m.where == "/nix") cfg.systemd.mounts)
  );
}
