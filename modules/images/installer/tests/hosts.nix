{
  inputs,
  pkgs,
  fakes,
}:
let
  inherit (pkgs) lib;
  describe = import ../../../../pkgs/bin/dotnix-installer/src/host.nix "krezh";
  installable = lib.filterAttrs (
    _: host: (host.config.disko.devices.disk or { }) != { }
  ) inputs.self.nixosConfigurations;

  check =
    name: host:
    let
      data = describe host;
      missing = builtins.filter (file: !builtins.pathExists file) data.secrets;
    in
    assert lib.assertMsg (
      host.config.disko.rootMountPoint == "/mnt"
    ) "${name}: the installer needs disko to mount the drives at /mnt";
    assert lib.assertMsg (
      host.config.fileSystems."/".fsType != "tmpfs" || data.nixSource != ""
    ) "${name}: / is in memory and the installer can't find where /nix is kept";
    assert lib.assertMsg (missing == [ ]) "${name}: missing secrets files ${toString missing}";
    data
    // {
      secrets = map (
        file:
        builtins.unsafeDiscardStringContext (
          builtins.replaceStrings [ "${inputs.self}" ] [ "/nix/store/source" ] file
        )
      ) data.secrets;
    };

  nixFiles =
    name:
    builtins.path {
      name = "host-${name}";
      path = ../../../hosts + "/${name}";
      filter = path: type: type == "directory" || lib.hasSuffix ".nix" path;
    };

  repo = pkgs.linkFarm "dotnix-installer-repo" (
    {
      "hosts.json" = pkgs.writeText "hosts.json" (builtins.toJSON (lib.mapAttrs check installable));
    }
    // lib.mapAttrs' (name: _: lib.nameValuePair "hosts/${name}" (nixFiles name)) installable
  );
in
pkgs.runCommand "dotnix-installer-hosts" { } ''
  DOTNIX_REPO=${repo} ${fakes}/bin/fakes -test.v -test.run '^TestRepoHosts$' | tee $out
  grep -q '^--- PASS: TestRepoHosts' $out
''
