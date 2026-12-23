{
  lib,
  pkgs,
  sizes ? [
    "2560x1440"
    "1920x1080"
  ],
}:
let
  drawn = lib.splitString "x" (lib.head sizes);
  python = pkgs.python3.withPackages (python: [
    python.numpy
    python.pillow
  ]);
in
pkgs.runCommand "island-plymouth"
  {
    nativeBuildInputs = [ python ];
    theme = pkgs.writeText "island.plymouth" ''
      [Plymouth Theme]
      Name=island
      Description=A light running round island's glass square, which its login screen pours out of
      ModuleName=script

      [script]
      ImageDir=/etc/plymouth/themes/island
      ScriptFile=/etc/plymouth/themes/island/island.script
    '';
    meta = {
      description = "Plymouth theme that becomes island's login screen";
      platforms = lib.platforms.linux;
    };
  }
  ''
    folder=$out/share/plymouth/themes/island
    mkdir -p $folder
    python3 -I ${./frames.py} $folder ${lib.escapeShellArgs sizes}
    cp $theme $folder/island.plymouth
    {
      echo 'drawn_width = ${lib.elemAt drawn 0};'
      echo 'drawn_height = ${lib.elemAt drawn 1};'
      cat ${./island.script}
    } > $folder/island.script
  ''
