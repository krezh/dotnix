{
  lib,
  pkgs,
}:
let
  id = "com.riangle.nimbra";
  gpuiVersion = "0.3.0";

  gpuiCrates = {
    gpui = "sha256-ksiSFijjmCE4BIo/dZ0VYECkQMopnJmXeoRy5MMRA1w=";
    gpui_platform_apple = "sha256-QMZuXHYe3UcK8ABrKAZnFlvGYHZ+S68fQm7tYxXufFI=";
    gpui_platform_linux = "sha256-Zh8d28Pdd48IP0vf/JMd/BOtAsbUwba0NMS4XbzxL1E=";
    gpui_platform_macos = "sha256-yCSurbfXGNZAfHy2GRKESonpSAhUGURrZBr3N2V9Ov0=";
    gpui_platform_windows = "sha256-lSh6ioQUZ5f3gqNB+rtZZQy0M8skxbAnEUBsOlswtwA=";
    gpui_renderer_d3d11 = "sha256-RdF3qbtRss6OxAIJuJvuRj2VceTLaERUbuhFVRLgdEc=";
  };

  unpackGpui = lib.concatStringsSep "\n" (
    lib.mapAttrsToList (name: hash: ''
      tar -xzf ${
        pkgs.fetchurl {
          url = "https://static.crates.io/crates/${name}/${name}-${gpuiVersion}.crate";
          inherit hash;
        }
      } -C third_party/gpui
      mv third_party/gpui/${name}-${gpuiVersion} third_party/gpui/${name}
      rm -f third_party/gpui/${name}/.cargo_vcs_info.json
    '') gpuiCrates
  );

  libraries = with pkgs; [
    cairo
    fontconfig
    freetype
    gdk-pixbuf
    glib
    gtk3
    libGL
    libsoup_3
    libx11
    libxcb
    libxcursor
    libxi
    libxkbcommon
    libxrandr
    openssl
    pango
    sqlcipher
    webkitgtk_4_1
  ];

  toolchain = pkgs.rust-bin.stable.latest.default;

  rustPlatform = pkgs.makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "nimbra";
  # renovate: datasource=github-releases depName=nimbra-mail/desktop
  version = "0.1.62";

  src = pkgs.fetchFromGitHub {
    owner = "nimbra-mail";
    repo = "desktop";
    tag = "v${finalAttrs.version}";
    hash = "sha256-ldQcHfHDWJ1F+J7FrO1wlBqqS5BaTCxA66o/ofIkKpM=";
  };

  cargoHash = "sha256-vDvu1T7znfaFKfafUmzzCmrgv9TF1F0N7OO3Uo4FDN8=";

  postPatch = ''
    mkdir -p third_party/gpui
    ${unpackGpui}
    git apply --whitespace=nowarn patches/gpui.patch
  '';

  nativeBuildInputs = [
    pkgs.git
    pkgs.pkg-config
    pkgs.wrapGAppsHook3
  ];

  buildInputs = libraries ++ [
    pkgs.aws-lc
    pkgs.glib-networking
  ];

  doCheck = false;

  postInstall = ''
    install -Dm644 linux/${id}.desktop -t "$out/share/applications"
    install -Dm644 linux/${id}.metainfo.xml -t "$out/share/metainfo"
    for icon in linux/icons/*/${id}.png; do
      size=$(basename "$(dirname "$icon")")
      install -Dm644 "$icon" "$out/share/icons/hicolor/$size/apps/${id}.png"
    done
  '';

  preFixup = ''
    gappsWrapperArgs+=(
      --prefix LD_LIBRARY_PATH : ${lib.makeLibraryPath (libraries ++ [ pkgs.vulkan-loader ])}
      --suffix LD_LIBRARY_PATH : /run/opengl-driver/lib
    )
  '';

  meta = {
    description = "Native email client written in Rust";
    homepage = "https://github.com/nimbra-mail/desktop";
    changelog = "https://github.com/nimbra-mail/desktop/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.mit;
    mainProgram = "nimbra";
    platforms = [ "x86_64-linux" ];
  };
})
