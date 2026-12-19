{
  lib,
  pkgs,
}:
let
  mingw = pkgs.pkgsCross.mingw-msvcrt-x86_64;
  toolchain = pkgs.rust-bin.stable.latest.minimal.override {
    targets = [ mingw.stdenv.hostPlatform.rust.rustcTarget ];
  };
  windowsRust = mingw.makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };

  runtimeLibraries = with pkgs; [
    libGL
    libpulseaudio
    libx11
    libxcb
    libxcursor
    libxi
    libxkbcommon
    libxrandr
    vulkan-loader
    wayland
  ];
in
pkgs.rustPlatform.buildRustPackage (
  finalAttrs:
  let
    gameLogin = windowsRust.buildRustPackage {
      pname = "openbnet-gamelogin";
      inherit (finalAttrs) version src cargoDeps;
      cargoBuildFlags = [
        "-p"
        "openbnet-gamelogin"
      ];
      doCheck = false;
    };
  in
  {
    pname = "openbnet";
    version = "0.1.0-unstable-2026-12-21";

    src = pkgs.fetchFromGitHub {
      owner = "GloriousEggroll";
      repo = "openbnet";
      rev = "e03c27a965aa87b94069caccdbd1ade84caccccd";
      hash = "sha256-e0jI83sEDP9Bn64Q/MOhyaGiKd7mlqeaX9yZfHtBYiA=";
    };

    cargoHash = "sha256-ghqN8e/JW7KWqicemkm7v0bSCyHfJJb9dd57GtYfIjA=";

    # The shop falls back to the browser without WPE WebKit, absent from nixpkgs.
    cargoBuildFlags = [
      "-p"
      "openbnet"
      "-p"
      "openbnet-webview"
      "-p"
      "openbnet-voice"
    ];

    nativeBuildInputs = [
      pkgs.pkg-config
      pkgs.wrapGAppsHook4
    ];

    buildInputs = [
      pkgs.aws-lc
      pkgs.glib-networking
      pkgs.gtk4
      pkgs.wayland
      pkgs.webkitgtk_6_0
    ];

    nativeCheckInputs = [
      pkgs.dbus
      pkgs.python3
    ];

    # Runner tests use exec -a to make sleep look like a game, which breaks multicall coreutils.
    preCheck = ''
      export PATH="${pkgs.coreutils.override { singleBinary = false; }}/bin:$PATH"
    '';

    postPatch = ''
      substituteInPlace crates/openbnet-runner/src/lib.rs \
        --replace-fail /usr/bin/umu-run ${lib.getExe pkgs.umu-launcher}
    '';

    postInstall = ''
      helpers="$out/libexec/openbnet"
      mkdir -p "$helpers"
      mv "$out/bin/openbnet-webview" "$out/bin/openbnet-voice" "$helpers/"
      install -m644 ${gameLogin}/bin/openbnet-gamelogin.exe "$helpers/"

      install -Dm644 crates/openbnet/assets/openbattlenet.desktop -t "$out/share/applications"
      install -Dm644 crates/openbnet/assets/openbattlenet.svg -t "$out/share/icons/hicolor/scalable/apps"
    '';

    # Keep GTK and library search paths out of games launched through umu.
    dontWrapGApps = true;
    postFixup = ''
      wrapGApp "$out/libexec/openbnet/openbnet-webview"
      wrapProgram "$out/libexec/openbnet/openbnet-voice" \
        --prefix LD_LIBRARY_PATH : ${
          lib.makeLibraryPath [
            pkgs.libpulseaudio
            pkgs.stdenv.cc.cc
          ]
        }
      patchelf --add-rpath "${lib.makeLibraryPath runtimeLibraries}" "$out/bin/openbattlenet"
      wrapProgram "$out/bin/openbattlenet" \
        --suffix PATH : "${
          lib.makeBinPath [
            pkgs.libcanberra
            pkgs.pipewire
            pkgs.xdg-utils
          ]
        }"
    '';

    meta = {
      description = "Open-source launcher for Battle.net games on Linux";
      homepage = "https://github.com/GloriousEggroll/openbnet";
      license = lib.licenses.gpl3Plus;
      mainProgram = "openbattlenet";
      platforms = [ "x86_64-linux" ];
    };
  }
)
