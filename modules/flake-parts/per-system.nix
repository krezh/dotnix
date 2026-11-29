{ inputs, lib, ... }:
{
  perSystem =
    {
      pkgs,
      system,
      config,
      ...
    }:
    {
      _module.args.pkgs = import inputs.nixpkgs {
        inherit system;
        config.allowUnfree = true;
        overlays = [ inputs.self.overlays.default ];
      };
      packages =
        (lib.scanPath.toAttrs {
          basePath = lib.relativeToRoot "pkgs";
          func = pkgs.callPackage;
          useBaseName = true;
        })
        // {
          island-tracy = pkgs.island.tracy;
          treefmt = config.treefmt.build.wrapper; # Expose treefmt wrapper to prevent GC
        };
    };
}
