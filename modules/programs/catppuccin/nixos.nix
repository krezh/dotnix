{ inputs, ... }:
{
  flake.modules.nixos.catppuccin = {
    imports = [
      inputs.catppuccin.nixosModules.catppuccin
    ];

    catppuccin = {
      enable = true;
      autoEnable = true;
      flavor = "mocha";
      accent = "blue";
      cache.enable = true;
      sources.palette = inputs.catppuccin-palette;
    };
  };
}
