{
  lib,
  pkgs,
}:

pkgs.stdenv.mkDerivation (finalAttrs: {
  pname = "aria2-next";
  # renovate: datasource=github-releases depName=AnInsomniacy/aria2-next
  version = "3.1.5";

  src = pkgs.fetchFromGitHub {
    owner = "AnInsomniacy";
    repo = "aria2-next";
    tag = "v${finalAttrs.version}";
    hash = "sha256-LfhDQZQBB8n4ivVSE4DFlCEDf7gGP81018RD4e2Gy+0=";
  };

  postPatch = ''
    patchShebangs third_party cmake tools
    substituteInPlace cmake/superbuild/Dependencies.cmake \
      --replace-fail "-DCMAKE_POSITION_INDEPENDENT_CODE=ON)" \
        "-DCMAKE_POSITION_INDEPENDENT_CODE=ON -DCMAKE_INSTALL_LIBDIR=lib)"
  '';

  nativeBuildInputs = with pkgs; [
    cmake
    makeBinaryWrapper
    ninja
    perl
    pkg-config
  ];

  hardeningDisable = [ "format" ];

  installPhase = ''
    runHook preInstall
    install -Dm755 aria2-next -t $out/bin
    runHook postInstall
  '';

  postFixup = ''
    wrapProgram $out/bin/aria2-next \
      --set-default SSL_CERT_FILE /etc/ssl/certs/ca-certificates.crt
  '';

  doInstallCheck = true;
  nativeInstallCheckInputs = [ pkgs.versionCheckHook ];

  meta = {
    description = "Download engine with aria2's command line and JSON-RPC, rebuilt on mature libraries";
    homepage = "https://github.com/AnInsomniacy/aria2-next";
    changelog = "https://github.com/AnInsomniacy/aria2-next/releases/tag/v${finalAttrs.version}";
    license = lib.licenses.gpl2Only;
    mainProgram = "aria2-next";
    platforms = lib.platforms.linux;
  };
})
