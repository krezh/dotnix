{ inputs, ... }:
{
  flake.modules.nixos.system-base =
    {
      lib,
      pkgs,
      config,
      ...
    }:
    {
      imports = [ inputs.fast-nix-gc.nixosModules.default ];
      nixpkgs = {
        config.allowUnfree = true;
        overlays = [ inputs.self.overlays.default ];
      };

      system.stateVersion = lib.mkDefault "24.05";

      i18n = {
        defaultLocale = lib.mkDefault "en_SE.UTF-8";
        extraLocales = "all";
        glibcLocales = pkgs.en-se-locale;
      };

      nix = {
        package = lib.mkDefault pkgs.lixPackageSets.latest.lix;
        settings = {
          keep-outputs = lib.mkDefault false;
          keep-derivations = lib.mkDefault false;
          warn-dirty = false;
          flake-registry = "";
          use-xdg-base-directories = true;
          accept-flake-config = true;
          always-allow-substitutes = true;
          builders-use-substitutes = true;
          use-cgroups = true;
          auto-optimise-store = true;
          log-format = "multiline-with-logs";
          warn-import-from-derivation = true;
          trusted-users = [ "@wheel" ];
          fallback = true;
          http-connections = 0;
          nix-path = lib.mkForce [ "nixpkgs=${inputs.nixpkgs}" ];
          experimental-features = [
            "nix-command"
            "flakes"
            "cgroups"
            "flake-self-attrs"
          ];
          extra-substituters = [
            "https://xilo.plexuz.xyz/c/admin/main"
            "https://nixsmith.plexuz.xyz/cache/main"
            "https://nix-community.cachix.org"
          ];
          extra-trusted-public-keys = [
            "xilo.plexuz.xyz/admin/main-1:nsKBG8CcrM2riqeEDUHEnsmdBhjGDs8pI6VU1R+4Ag0="
            "nixsmith-main-1:JYdriqW2OjUL78fxhJsyx/UKc0u0QU9xQ5Dri5ahN5w="
            "nix-community.cachix.org-1:mB9FSh9qf2dCimDSUo8Zy7bkq5CX+/rkCWyvRCYg3Fs="
          ];
        };
        gc.automatic = false;
        channel.enable = lib.mkForce false;
      };

      services.fast-nix-gc = {
        enable = true;
        automatic = true;
        dates = lib.mkDefault "weekly";
      };

      nix.registry.nixpkgs.flake = inputs.nixpkgs;

      time.timeZone = "Europe/Stockholm";

      environment.variables = {
        TZ = config.time.timeZone;
      };

      documentation = {
        enable = lib.mkForce false;
        man = {
          enable = lib.mkForce false;
          cache.enable = lib.mkForce false;
        };
      };
    };
}
