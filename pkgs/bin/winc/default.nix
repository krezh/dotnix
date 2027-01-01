{
  lib,
  pkgs,
}:
let
  remoteServers = {
    "x86_64-unknown-linux-musl" = "Linux-x86_64";
    "aarch64-unknown-linux-musl" = "Linux-aarch64";
  };

  toolchain = pkgs.rust-bin.stable.latest.minimal.override {
    targets = lib.attrNames remoteServers;
  };

  rustPlatform = pkgs.makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };

  runtimeLibraries = with pkgs; [
    fontconfig
    libx11
    libxcb
    libxcursor
    libxi
    libxkbcommon
    libxrandr
    wayland
  ];
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "winc";
  # renovate: datasource=github-releases depName=DEEIX-AI/Winc
  version = "0.4.408";

  src = pkgs.fetchFromGitHub {
    owner = "DEEIX-AI";
    repo = "Winc";
    tag = "v${finalAttrs.version}";
    hash = "sha256-hjwnzUd7W+3BEI+TH2mfymfttI2m/eD+6zZKjN/ECbg=";
  };

  cargoHash = "sha256-QdjK+43dMwcCvx/BBgHlYa9xdMlm0obG6s4Tgae84wY=";

  cargoBuildFlags = [
    "--package"
    "winc"
    "--package"
    "winc-pty"
  ];

  env = {
    CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER = "rust-lld";
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER = "rust-lld";
  };

  nativeBuildInputs = [
    pkgs.makeWrapper
    pkgs.pkg-config
  ];

  buildInputs = runtimeLibraries;

  doCheck = false;

  postBuild = ''
    ${lib.concatMapStringsSep "\n" (
      target: "cargo build --release --offline --package winc-server --target ${target}"
    ) (lib.attrNames remoteServers)}
    cargo run --offline --package xtask -- icons icons
  '';

  postInstall = ''
    ${lib.concatStringsSep "\n" (
      lib.mapAttrsToList (
        target: system:
        "install -Dm755 target/${target}/release/winc-server $out/lib/winc/winc-server-${system}"
      ) remoteServers
    )}
    install -Dm644 release/linux/*.desktop -t $out/share/applications
    install -Dm644 release/linux/winc.xml -t $out/share/mime/packages
    install -Dm644 icons/winc.png -t $out/share/icons/hicolor/256x256/apps
    install -Dm644 crates/winc-app/assets/icon.svg $out/share/icons/hicolor/scalable/apps/winc.svg
    install -Dm644 crates/winc-app/assets/file-icons/project.svg \
      $out/share/icons/hicolor/scalable/mimetypes/application-x-winc-project.svg
    install -Dm644 release/linux/file-manager/*.desktop -t $out/share/kio/servicemenus
    install -Dm644 release/linux/file-manager/*.nemo_action -t $out/share/nemo/actions
  '';

  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath runtimeLibraries} $out/bin/winc
    wrapProgram $out/bin/winc \
      --suffix PATH : ${
        lib.makeBinPath [
          pkgs.curl
          pkgs.git
          pkgs.poppler-utils
        ]
      }
  '';

  meta = {
    description = "Lighter, faster, more comfortable desktop editor";
    homepage = "https://winc.si";
    changelog = "https://github.com/DEEIX-AI/Winc/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.gpl3Plus;
    mainProgram = "winc";
    platforms = lib.platforms.linux;
  };
})
