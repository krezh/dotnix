{ inputs, lib, ... }:
{
  options.flake = {
    lib = lib.mkOption {
      type = lib.types.attrsOf lib.types.unspecified;
      default = { };
    };
    image = lib.mkOption {
      type = lib.types.lazyAttrsOf lib.types.raw;
      default = { };
    };
    images = lib.mkOption {
      type = lib.types.lazyAttrsOf lib.types.raw;
      default = { };
    };
  };

  config.flake.lib = {
    mkNixos =
      {
        name,
        system ? throw "Host ${name} is missing a system type. Requires something like \"system = \"x86_64-linux\";\"",
        stateVersion ? null,
        ci ? true,
        description ? "",
      }:
      {
        ${name} =
          (inputs.nixpkgs.lib.nixosSystem {
            specialArgs = {
              inherit lib;
            };
            modules = [
              inputs.self.modules.nixos.${name}
              {
                nixpkgs.hostPlatform = lib.mkDefault system;
                networking.hostName = lib.mkDefault name;
              }
            ]
            ++ lib.optional (stateVersion != null) { system.stateVersion = stateVersion; };
          })
          // {
            inherit ci description;
          };
      };
    mkImage =
      {
        name,
        system ? "x86_64-linux",
        stateVersion ? null,
        tests ? { },
      }:
      let
        nixos = inputs.nixpkgs.lib.nixosSystem {
          specialArgs = { inherit lib; };
          modules = [
            inputs.self.image.${name}
            {
              nixpkgs.hostPlatform = lib.mkDefault system;
            }
          ]
          ++ lib.optional (stateVersion != null) { system.stateVersion = stateVersion; };
        };
      in
      {
        ${name} = nixos.config.system.build.image.overrideAttrs (old: {
          passedTests = map toString (builtins.attrValues tests);
          passthru = (old.passthru or { }) // {
            inherit tests;
          };
        });
      };
  };
}
