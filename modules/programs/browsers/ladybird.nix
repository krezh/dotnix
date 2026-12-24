{ inputs, ... }:
{
  flake.modules.homeManager.browsers =
    { pkgs, ... }:
    {
      home.packages = [ inputs.ladybird.packages.${pkgs.stdenv.hostPlatform.system}.default ];
    };
}
