{
  lib,
  pkgs,
}:
let
  id = "com.riangle.nimbra";

  patchedCrates = {
    accesskit_atspi_common = {
      version = "0.19.1";
      hash = "sha256-Aj2g5Ql/Rt9wktUoCwLvubv42TKY2uztQmUkY+NX1jY=";
    };
    accesskit_unix = {
      version = "0.22.1";
      hash = "sha256-A+FW7TgC417v6JTvJnG8bIiTA9in4RC14bSPUEuRNi8=";
    };
    cosmic-text = {
      version = "0.19.0";
      hash = "sha256-vhe2iFENk0zhP0iivrpwDhFYPigeD9qZwiuyVqFO2nM=";
    };
    gpui = {
      version = "0.3.0";
      hash = "sha256-ksiSFijjmCE4BIo/dZ0VYECkQMopnJmXeoRy5MMRA1w=";
    };
    gpui_platform_apple = {
      version = "0.3.0";
      hash = "sha256-QMZuXHYe3UcK8ABrKAZnFlvGYHZ+S68fQm7tYxXufFI=";
    };
    gpui_platform_linux = {
      version = "0.3.0";
      hash = "sha256-Zh8d28Pdd48IP0vf/JMd/BOtAsbUwba0NMS4XbzxL1E=";
    };
    gpui_platform_macos = {
      version = "0.3.0";
      hash = "sha256-yCSurbfXGNZAfHy2GRKESonpSAhUGURrZBr3N2V9Ov0=";
    };
    gpui_platform_windows = {
      version = "0.3.0";
      hash = "sha256-lSh6ioQUZ5f3gqNB+rtZZQy0M8skxbAnEUBsOlswtwA=";
    };
    gpui_renderer_d3d11 = {
      version = "0.3.0";
      hash = "sha256-RdF3qbtRss6OxAIJuJvuRj2VceTLaERUbuhFVRLgdEc=";
    };
    gpui_renderer_wgpu = {
      version = "0.3.0";
      hash = "sha256-ThjGHtb8jFh4ihTYRxOKYB+A41KYx6UcA+UGNiSrGmA=";
    };
  };

  unpackCrates = lib.concatStringsSep "\n" (
    lib.mapAttrsToList (name: crate: ''
      tar -xzf ${
        pkgs.fetchurl {
          url = "https://static.crates.io/crates/${name}/${name}-${crate.version}.crate";
          inherit (crate) hash;
        }
      } -C third_party/gpui
      mv third_party/gpui/${name}-${crate.version} third_party/gpui/${name}
      rm -f third_party/gpui/${name}/.cargo_vcs_info.json
    '') patchedCrates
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
    wayland
    webkitgtk_4_1
  ];

  wpewebkit = import ./wpewebkit.nix { inherit lib pkgs; };

  toolchain = pkgs.rust-bin.stable.latest.default;

  rustPlatform = pkgs.makeRustPlatform {
    cargo = toolchain;
    rustc = toolchain;
  };
in
rustPlatform.buildRustPackage (finalAttrs: {
  pname = "nimbra";
  # renovate: datasource=github-releases depName=nimbra-mail/desktop
  version = "0.1.87";

  src = pkgs.fetchFromGitHub {
    owner = "nimbra-mail";
    repo = "desktop";
    tag = "v${finalAttrs.version}";
    hash = "sha256-xFM+awWXZwF5jBTsz1vVqvB7MFF2mPI05+EUA+R/Bas=";
  };

  cargoHash = "sha256-+hjWWNH99Ag2z+cIZABUf+NrPRKahaAH8tfdG5E51e0=";

  postPatch = ''
    mkdir -p third_party/gpui
    ${unpackCrates}
    git apply --whitespace=nowarn patches/gpui.patch

    substituteInPlace src/webview/wpe/sandbox.rs \
      --replace-fail '["/usr/bin/bwrap", "/usr/bin/xdg-dbus-proxy"]' \
        '["${lib.getExe pkgs.bubblewrap}", "${lib.getExe pkgs.xdg-dbus-proxy}"]' \
      --replace-fail 'const FOLDERS: [&str; 7] = [' \
        'const FOLDERS: [&str; 8] = [ "${builtins.storeDir}",'
  '';

  nativeBuildInputs = [
    pkgs.git
    pkgs.pkg-config
    pkgs.wrapGAppsHook3
  ];

  buildInputs = libraries ++ [
    pkgs.aws-lc
    pkgs.glib-networking
    wpewebkit
  ];

  doCheck = false;

  postInstall = ''
    install -Dm755 target/${pkgs.stdenv.hostPlatform.rust.rustcTarget}/release/libnimbra_wpe.so \
      -t "$out/lib/nimbra"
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

  passthru = { inherit wpewebkit; };

  meta = {
    description = "Native email client written in Rust";
    homepage = "https://github.com/nimbra-mail/desktop";
    changelog = "https://github.com/nimbra-mail/desktop/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.mit;
    mainProgram = "nimbra";
    platforms = [ "x86_64-linux" ];
  };
})
