{
  lib,
  pkgs,
}:
let
  src = builtins.path {
    path = ./src;
    name = "dotnix-installer-src";
  };
in
pkgs.buildGoApplication {
  pname = "dotnix-installer";
  version = "0.1.0";
  inherit src;

  go = pkgs.go-bin.latestStable;
  modules = "${src}/govendor.toml";
  ldflags = [
    "-s"
    "-w"
  ];
  nativeBuildInputs = [ pkgs.makeWrapper ];
  postInstall = ''
    mv $out/bin/dotnix-installer $out/bin/magic
    wrapProgram $out/bin/magic --suffix PATH : ${
      lib.makeBinPath [
        pkgs.age-plugin-yubikey
        pkgs.coreutils
        pkgs.gitMinimal
        pkgs.networkmanager
        pkgs.nixos-install
        pkgs.systemd
        pkgs.util-linux
      ]
    }
  '';

  meta = {
    description = "Terminal installer for dotnix hosts";
    homepage = "https://github.com/krezh/dotnix";
    license = lib.licenses.mit;
    mainProgram = "magic";
  };
}
