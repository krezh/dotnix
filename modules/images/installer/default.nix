{ inputs, ... }:
{
  flake.images = inputs.self.lib.mkImage rec {
    name = "installer";
    system = "x86_64-linux";
    stateVersion = "26.11";
    tests = import ./tests { inherit inputs system; };
  };

  flake.image.installer =
    { pkgs, lib, ... }:
    {
      imports = [
        "${inputs.nixpkgs}/nixos/modules/installer/cd-dvd/installation-cd-minimal.nix"
        inputs.self.modules.nixos.system-base
      ];

      networking.hostName = "dotnix-installer";

      time.timeZone = "Europe/Stockholm";
      console.keyMap = "sv-latin1";
      console.colors = [
        "1e1e2e"
        "f38ba8"
        "a6e3a1"
        "f9e2af"
        "89b4fa"
        "cba6f7"
        "94e2d5"
        "cdd6f4"
        "9399b2"
        "f38ba8"
        "a6e3a1"
        "f9e2af"
        "89b4fa"
        "cba6f7"
        "94e2d5"
        "cdd6f4"
      ];

      zramSwap = {
        enable = true;
        memoryPercent = 200;
      };
      fileSystems = lib.mkImageMediaOverride {
        "/nix/.rw-store" = lib.mkImageMediaOverride {
          options = [
            "size=150%"
            "nr_inodes=0"
          ];
        };
      };

      security.sudo.wheelNeedsPassword = false;

      services.pcscd.enable = true;

      boot.supportedFilesystems = [
        "exfat"
        "ntfs"
        "ext4"
        "btrfs"
        "vfat"
        "xfs"
        "zfs"
      ];

      # enable SSH in the boot process
      systemd.services.sshd.wantedBy = pkgs.lib.mkForce [ "multi-user.target" ];

      users.users.nixos.openssh.authorizedKeys.keys = [
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIEMe4X4oNA8PRUHrOk5RIrpxpzzcBvJyQa8PyaQj3BPp"
      ];

      services.getty.helpLine = lib.mkForce ''
        ╔══════════════════════════════════════════╗
        ║  DotNix NixOS installer ISO              ║
        ║                                          ║
        ║  Type: magic                             ║
        ║  (interactive install wizard)            ║
        ╚══════════════════════════════════════════╝
      '';

      image.baseName = lib.mkForce "dotnix-installer";
      isoImage.volumeID = lib.mkForce "DOTNIX_INSTALLER";

      environment.systemPackages = [
        pkgs.neovim
        pkgs.gitMinimal
        pkgs.sops
        pkgs.age-plugin-yubikey
        inputs.disko.packages.${pkgs.stdenv.hostPlatform.system}.disko-install
        inputs.disko.packages.${pkgs.stdenv.hostPlatform.system}.disko
        pkgs.nvme-cli
        pkgs.smartmontools
        pkgs.pciutils
        pkgs.usbutils
        pkgs.gptfdisk
        pkgs.iw
        pkgs.tcpdump
        pkgs.wireguard-tools
        pkgs.tmux
        pkgs.btop
        pkgs.rsync
        pkgs.dotnix-installer
      ];
    };
}
