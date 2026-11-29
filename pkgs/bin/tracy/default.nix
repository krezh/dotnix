{
  lib,
  pkgs,
}:
let
  pname = "tracy";
  # renovate: datasource=github-releases depName=wolfpld/tracy
  version = "0.15.0";
  src = pkgs.fetchFromGitHub {
    owner = "wolfpld";
    repo = "tracy";
    tag = "v${version}";
    hash = "sha256-Jzlw1wXNQ/pYhIK+jN47SGCMPftdH4QoDrmh36++VXE=";
  };

  fromSystem = [
    "freetype"
    "glfw"
    "libcurl"
    "pugixml"
  ];
  vendored = map (
    dep:
    dep
    // {
      src = pkgs.fetchFromGitHub {
        inherit (dep)
          owner
          repo
          rev
          hash
          ;
      };
    }
  ) (lib.filter (dep: !lib.elem dep.name fromSystem) (lib.importJSON ./deps.json));
in
pkgs.stdenv.mkDerivation {
  inherit pname version src;

  postUnpack = ''
    mkdir vendored
  ''
  + lib.concatMapStrings (dep: ''
    cp -R ${dep.src} vendored/${dep.name}
    chmod -R u+w vendored/${dep.name}
    if [ -f vendored/${dep.name}/cmake/CPM.cmake ]; then
      cp "$sourceRoot/cmake/CPM.cmake" vendored/${dep.name}/cmake/CPM.cmake
    fi
    if [ -d vendored/${dep.name}/3ps/wayland-protocols ]; then
      rm -r vendored/${dep.name}/3ps/wayland-protocols
      ln -s ${pkgs.wayland-protocols}/share/wayland-protocols vendored/${dep.name}/3ps/wayland-protocols
    fi
    appendToVar cmakeFlags "-DCPM_${dep.name}_SOURCE=$PWD/vendored/${dep.name}"
  '') vendored;

  postPatch = ''
    substituteInPlace cmake/manual.cmake \
      --replace-fail ' OR NOT _pandoc_version STREQUAL "pandoc ''${PANDOC_VERSION}"' ""
  '';

  cmakeDir = "../profiler";

  cmakeFlags = [
    (lib.cmakeBool "NO_ISA_EXTENSIONS" true)
    (lib.cmakeBool "NO_CCACHE" true)
    (lib.cmakeBool "NO_MOLD_LINKER" true)
  ];

  nativeBuildInputs = [
    pkgs.cmake
    pkgs.ninja
    pkgs.pkg-config
    pkgs.wayland-scanner
    pkgs.python3
    pkgs.pandoc
  ];

  buildInputs = [
    pkgs.curl
    pkgs.dbus
    pkgs.freetype
    pkgs.libglvnd
    pkgs.libxkbcommon
    pkgs.pugixml
    pkgs.wayland
    pkgs.wayland-protocols
  ];

  postBuild = ''
    for tool in capture csvexport; do
      cmake -S ../$tool -B $tool -G Ninja $cmakeFlags \
        -DCMAKE_BUILD_TYPE=Release \
        -DPATCH_EXECUTABLE=${pkgs.coreutils}/bin/true
      ninja -C $tool
    done
  '';

  installPhase = ''
    runHook preInstall
    install -Dm555 tracy-profiler capture/tracy-capture csvexport/tracy-csvexport -t $out/bin
    install -Dm444 ../extra/desktop/application-tracy.xml $out/share/mime/packages/application-tracy.xml
    install -Dm444 ../extra/desktop/tracy.desktop $out/share/applications/tracy.desktop
    install -Dm444 ../icon/icon.svg $out/share/icons/hicolor/scalable/apps/tracy.svg
    runHook postInstall
  '';

  passthru.updateDeps = pkgs.writeShellApplication {
    name = "tracy-update-deps";
    runtimeInputs = [
      pkgs.gawk
      pkgs.gnugrep
      pkgs.jq
    ];
    text = ''
      exec bash ${./update-deps.sh} ${src} "$@"
    '';
  };

  meta = {
    description = "Real time, nanosecond resolution frame profiler";
    homepage = "https://github.com/wolfpld/tracy";
    changelog = "https://github.com/wolfpld/tracy/releases/tag/v${version}";
    license = lib.licenses.bsd3;
    platforms = lib.platforms.linux;
    mainProgram = "tracy-profiler";
  };
}
