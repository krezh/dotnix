{
  inputs,
  pkgs,
  installer,
  fakes,
  persist,
}:
let
  inherit (pkgs) lib;
  inherit (inputs)
    nixpkgs
    disko
    sops-nix
    impermanence
    ;

  live =
    (nixpkgs.lib.nixosSystem {
      specialArgs.lib = nixpkgs.lib // inputs.self.lib;
      modules = [
        inputs.self.image.installer
        {
          nixpkgs.hostPlatform = "x86_64-linux";
          system.stateVersion = "26.11";
        }
      ];
    }).config;

  flakeFile = pkgs.writeText "flake.nix" ''
    {
      inputs.nixpkgs.url = "path:${nixpkgs.outPath}";
      inputs.disko.url = "path:${disko.outPath}";
      inputs.disko.inputs.nixpkgs.follows = "nixpkgs";
      inputs.sops-nix.url = "path:${sops-nix.outPath}";
      inputs.sops-nix.inputs.nixpkgs.follows = "nixpkgs";
      inputs.impermanence = { url = "path:${impermanence.outPath}"; flake = false; };
      outputs = { nixpkgs, disko, sops-nix, impermanence, ... }: {
        nixosConfigurations.testbox = import ./box.nix {
          inherit nixpkgs disko sops-nix;
          impermanence.nixosModules.impermanence = "''${impermanence}/nixos.nix";
        } // { description = "Test box"; };
        nixosConfigurations.other = nixpkgs.lib.nixosSystem { modules = [ { nixpkgs.hostPlatform = "x86_64-linux"; } ]; };
      };
    }
  '';

  boxSrc = pkgs.runCommand "box-src" { } ''
    cp -r ${./box} $out
    chmod -R u+w $out
    cd $out
    cp ${flakeFile} flake.nix
    cp ${../../../system/impermanence.nix} impermanence.nix
    echo ${lib.boolToString persist} > persist.nix
    ${fakes}/bin/make-fixture password "$(${lib.getExe pkgs.mkpasswd} -m sha-512 -S saltsalt hunter2)"
  '';

  build =
    (import "${boxSrc}/box.nix" {
      inherit nixpkgs disko sops-nix;
      impermanence.nixosModules.impermanence = "${impermanence}/nixos.nix";
    }).config.system.build;

  withInputs = drv: [
    drv
    drv.drvPath
    drv.inputDerivation
  ];

  closure = pkgs.closureInfo {
    rootPaths = [
      boxSrc
      pkgs.stdenv.drvPath
      (pkgs.closureInfo { rootPaths = [ ]; }).drvPath
      pkgs.stdenvNoCC
      pkgs.perlPackages.ConfigIniFiles
      pkgs.perlPackages.FileSlurp
      pkgs.jq
      nixpkgs.outPath
      disko.outPath
      sops-nix.outPath
      impermanence.outPath
      build.toplevel.drvPath
      build.toplevel.inputDerivation
    ]
    ++ withInputs build.destroyFormatMount
    ++ withInputs build.mount
    ++ withInputs build.etc;
  };

  failOnce = lib.hiPrio (
    pkgs.writeShellScriptBin "nixos-install" ''
      if [ ! -e /tmp/failed-once ]; then
        mkdir -p /mnt/nix
        touch /tmp/failed-once /mnt/nix/kept
        echo "error: simulated download failure"
        exit 1
      fi
      exec ${pkgs.nixos-install}/bin/nixos-install "$@"
    ''
  );
in
pkgs.testers.nixosTest {
  name = "dotnix-installer${lib.optionalString persist "-persist"}";
  nodes.machine = {
    virtualisation = {
      memorySize = 3072;
      cores = 4;
      emptyDiskImages =
        map
          (serial: {
            size = 5120;
            driveConfig.deviceExtraOpts.serial = serial;
          })
          [
            "DISKA"
            "DISKB"
            "DISKC"
          ];
    };
    environment.systemPackages = [
      (lib.hiPrio fakes)
      installer
      failOnce
      disko.packages.x86_64-linux.disko
      pkgs.tmux
      pkgs.gitMinimal
    ];
    environment.etc."install-closure".source = "${closure}/store-paths";
    nix.package = live.nix.package;
    nix.settings = lib.mkForce (
      live.nix.settings
      // {
        substituters = [ ];
        extra-substituters = [ ];
      }
    );
    security.sudo.wheelNeedsPassword = false;
    users.users.nixos = {
      isNormalUser = true;
      extraGroups = [ "wheel" ];
    };
    systemd.services.web = {
      wantedBy = [ "multi-user.target" ];
      serviceConfig.ExecStart = "${pkgs.busybox}/bin/busybox httpd -f -p 8000 -h /etc";
    };
  };
  testScript = ''
    import time

    PERSIST = ${if persist then "True" else "False"}
    BOX = "${boxSrc}"
    QEMU = "${pkgs.qemu_test}/bin/qemu-kvm"
    FIRMWARE = "${pkgs.OVMF.firmware}"

    ${builtins.readFile ./install.py}
  '';
}
