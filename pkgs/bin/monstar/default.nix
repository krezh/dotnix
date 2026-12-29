{
  lib,
  pkgs,
}:

pkgs.stdenv.mkDerivation (finalAttrs: {
  pname = "monstar";
  # renovate: datasource=github-releases depName=rockorager/monstar
  version = "1.5.0";

  src = pkgs.fetchFromGitHub {
    owner = "rockorager";
    repo = "monstar";
    tag = "v${finalAttrs.version}";
    hash = "sha256-J6MQtE9Epz6to6RWSBoLEN5OTr1XMCHdh4EfIq92vdY=";
  };

  patches = [
    ./mouse-click-actions.patch
  ];

  zigDeps = pkgs.zig_0_17.fetchDeps {
    inherit (finalAttrs) src pname version;
    fetchAll = true;
    hash = "sha256-+RHHikQBWuEaN/iHEskvimiJwfdBr3CiWILHzC5osPI=";
  };

  nativeBuildInputs = [
    pkgs.zig_0_17
    pkgs.pkg-config
    pkgs.ncurses
  ];

  buildInputs = [
    pkgs.wayland
    pkgs.wayland-scanner
    pkgs.wayland-protocols
    pkgs.fontconfig
    pkgs.freetype
    pkgs.harfbuzz
    pkgs.libxkbcommon
    pkgs.vulkan-headers
  ];

  postConfigure = ''
    ln -s ${finalAttrs.zigDeps} "$ZIG_GLOBAL_CACHE_DIR/p"
  '';

  postFixup = ''
    patchelf --add-rpath ${lib.makeLibraryPath [ pkgs.vulkan-loader ]} $out/bin/monstar
  '';

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    TERMINFO="$out/share/terminfo" infocmp -x monstar >/dev/null
    $out/bin/monstar --version | grep -F ${finalAttrs.version}
    runHook postInstallCheck
  '';

  meta = {
    description = "Wayland terminal emulator built on libghostty";
    homepage = "https://github.com/rockorager/monstar";
    changelog = "https://github.com/rockorager/monstar/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.mit;
    platforms = lib.platforms.linux;
    mainProgram = "monstar";
  };
})
