{ inputs, ... }:
let
  user = "krezh";
in
{
  flake.modules.nixos.thor = {
    imports = [
      inputs.self.modules.nixos.${user}
    ];
    security.pam.services.${user}.enableGnomeKeyring = true;
    users.users.${user}.extraGroups = [ "tss" ]; # tss group has access to TPM devices

    home-manager.users.${user} = {
      homeModules.island.login.enable = true;
      targets.network-online.enable = true;
      autostart.enableXdgAutostart = true;

      imports = with inputs.self.modules.homeManager; [
        system-desktop
        desktop-shell
        desktop-utils
        terminal
        editors
        browsers
        media
        mail
        ai
        kubernetes
        office
        hyprland
        umbriel
        gaming
      ];
    };
  };
}
