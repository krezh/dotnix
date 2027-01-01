{ inputs, ... }:
{
  flake.modules.nixos.jotunheim = {
    imports = [ inputs.comin.nixosModules.comin ];

    # Enable after pushing the dotnix-installer commit (re-keyed secrets) to main.
    services.comin = {
      enable = false;
      remotes = [
        {
          name = "origin";
          url = "https://github.com/krezh/dotnix.git";
          branches.main.name = "main";
        }
      ];
    };
  };
}
