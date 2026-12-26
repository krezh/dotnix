{ inputs, ... }:
{
  flake.nixosConfigurations = inputs.self.lib.mkNixos {
    name = "thor-wsl";
    system = "x86_64-linux";
    stateVersion = "24.05";
    description = "WSL";
  };
}
