{ inputs, system }:
let
  pkgs = inputs.nixpkgs.legacyPackages.${system};
  installer = inputs.self.packages.${system}.dotnix-installer;
  fakes = installer.overrideAttrs {
    pname = "dotnix-installer-fakes";
    doCheck = false;
    buildPhase = "go test -c -o fakes .";
    installPhase = ''
      install -D fakes $out/bin/fakes
      ln -s fakes $out/bin/age-plugin-yubikey
      ln -s fakes $out/bin/make-fixture
    '';
    postInstall = "";
  };
  install =
    persist:
    import ./install.nix {
      inherit
        inputs
        pkgs
        installer
        fakes
        persist
        ;
    };
in
{
  hosts = import ./hosts.nix { inherit inputs pkgs fakes; };
  install = install false;
  install-persist = install true;
}
