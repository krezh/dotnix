{
  nixpkgs,
  disko,
  sops-nix,
  impermanence,
}:
let
  inherit (nixpkgs) lib;
in
lib.nixosSystem {
  system = "x86_64-linux";
  modules =
    lib.optional (import ./persist.nix)
      (import ./impermanence.nix { inputs = { inherit impermanence; }; }).flake.modules.nixos.impermanence
    ++ [
      disko.nixosModules.disko
      sops-nix.nixosModules.sops
      ./modules/hosts/testbox/disk.nix
      "${nixpkgs}/nixos/modules/testing/test-instrumentation.nix"
      "${nixpkgs}/nixos/modules/profiles/qemu-guest.nix"
      (
        { config, ... }:
        {
          networking.hostName = "testbox";
          environment.etc."git-tracked".source = lib.fileset.toSource {
            root = ./.;
            fileset = lib.fileset.gitTracked ./.;
          };
          system.stateVersion = "26.11";
          documentation.enable = false;
          boot.loader = {
            systemd-boot.enable = true;
            timeout = 0;
            efi.canTouchEfiVariables = false;
          };
          sops = {
            defaultSopsFile = ./secrets.sops.yaml;
            age = {
              keyFile = "/home/krezh/.config/sops/age/keys.txt";
              sshKeyPaths = [ "/etc/ssh/ssh_host_ed25519_key" ];
            };
            gnupg.sshKeyPaths = [ ];
            secrets = {
              password.neededForUsers = true;
              note = { };
            };
          };
          users.mutableUsers = false;
          users.users.krezh = {
            isNormalUser = true;
            uid = 1000;
            hashedPasswordFile = config.sops.secrets.password.path;
          };
        }
      )
    ];
}
