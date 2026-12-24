{
  lib,
  pkgs,
}:
pkgs.stdenvNoCC.mkDerivation (finalAttrs: {
  pname = "runner";
  # renovate: datasource=github-releases depName=yicheng47/runner
  version = "0.22.3";

  src = pkgs.fetchurl {
    url = "https://github.com/yicheng47/runner/releases/download/v${finalAttrs.version}/Runner_${finalAttrs.version}_linux-x64.deb";
    hash = "sha256-QVNEHSPMWKKurVBlCY/C87syc4hPJrkJrysiPw1BDao=";
  };

  nativeBuildInputs = with pkgs; [
    autoPatchelfHook
    dpkg
  ];

  buildInputs = with pkgs; [
    stdenv.cc.cc.lib
    libxcb
    libxkbcommon
  ];

  runtimeDependencies = map lib.getLib [
    pkgs.libglvnd
    pkgs.vulkan-loader
    pkgs.wayland
  ];

  installPhase = ''
    runHook preInstall

    mv usr "$out"
    rm "$out/lib/runner/install.sh"

    # Runner locates its CLI sidecar beside the real executable.
    mkdir -p "$out/bin"
    ln -s ../lib/runner/Runner "$out/bin/runner-app"
    ln -s ../lib/runner/runner-agent-cli "$out/bin/runner"
    ln -s ../lib/runner/runnerd "$out/bin/runnerd"

    substituteInPlace "$out/share/applications/runner.desktop" \
      --replace-fail 'Exec=runner-app' "Exec=$out/bin/runner-app"
    substituteInPlace "$out/lib/systemd/user/runnerd.service" \
      --replace-fail '/usr/lib/runner/runnerd' "$out/bin/runnerd"

    runHook postInstall
  '';

  meta = {
    description = "Desktop terminal multiplexer for coding agents";
    homepage = "https://github.com/yicheng47/runner";
    license = lib.licenses.mit;
    platforms = [ "x86_64-linux" ];
    mainProgram = "runner-app";
  };
})
