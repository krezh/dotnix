{ inputs, ... }:
{
  flake.modules.homeManager.browsers =
    { pkgs, ... }:
    {
      home.packages = [ inputs.ardia.packages.${pkgs.stdenv.hostPlatform.system}.default ];
    };
}
