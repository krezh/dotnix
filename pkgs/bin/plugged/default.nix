{
  lib,
  pkgs,
}:
let
  id = "io.github.TriptoAfsin.Plugged";

  libraries = with pkgs; [
    alsa-lib
    fontconfig
    freetype
    libx11
    libxcb
    libxkbcommon
    wayland
    zstd
  ];

  toolchain = pkgs.rust-bin.stable.latest.default;

  rustPlatform = pkgs.makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "plugged";
  # renovate: datasource=github-releases depName=TriptoAfsin/plugged
  version = "1.2.0";

  src = pkgs.fetchFromGitHub {
    owner = "TriptoAfsin";
    repo = "plugged";
    tag = "v${finalAttrs.version}";
    hash = "sha256-uKzEMsLul7gRZojFEYT6/3mhGhf1hGZRm0IKHQy2EL0=";
  };

  cargoHash = "sha256-OWSml6l3KCq6V2j1FHoZx6KARJa1LYJM7mIjd8dCl1o=";

  postPatch = ''
    substituteInPlace crates/plugged-probe/src/linux.rs \
      --replace-fail /usr/share/hwdata ${pkgs.hwdata}/share/hwdata
    substituteInPlace crates/plugged/src/login.rs \
      --replace-fail 'std::env::current_exe().ok()' 'Some("plugged".into())'
  '';

  cargoBuildFlags = [
    "--package"
    "plugged"
  ];

  nativeBuildInputs = [
    pkgs.makeWrapper
    pkgs.pkg-config
    rustPlatform.bindgenHook
  ];

  buildInputs = libraries;

  doCheck = false;

  postInstall = ''
    install -Dm644 packaging/linux/${id}.desktop -t "$out/share/applications"
    install -Dm644 packaging/linux/${id}.metainfo.xml -t "$out/share/metainfo"
    mkdir -p "$out/share/icons"
    cp -r packaging/linux/icons/hicolor "$out/share/icons/"
    wrapProgram "$out/bin/plugged" \
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath (libraries ++ [ pkgs.vulkan-loader ])} \
      --suffix LD_LIBRARY_PATH : /run/opengl-driver/lib \
      --suffix PATH : ${
        lib.makeBinPath [
          pkgs.iw
          pkgs.udisks
          pkgs.xrandr
        ]
      }
  '';

  meta = {
    description = "Hardware inspector showing what is plugged in, how it is connected and at what speed";
    homepage = "https://github.com/TriptoAfsin/plugged";
    changelog = "https://github.com/TriptoAfsin/plugged/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.agpl3Plus;
    mainProgram = "plugged";
    platforms = lib.platforms.linux;
  };
})
