{
  lib,
  pkgs,
}:

(pkgs.buildGoModule.override { go = pkgs.go-bin.latestStable; }) (finalAttrs: {
  pname = "flate";
  # renovate: datasource=github-releases depName=home-operations/flate
  version = "0.8.4";

  src = pkgs.fetchFromGitHub {
    owner = "home-operations";
    repo = "flate";
    tag = "v${finalAttrs.version}";
    hash = "sha256-849pEoUXtzAmMckAsb2ZXOSmCkVXYMy/4GdyLj8abBM=";
  };

  doCheck = false;

  vendorHash = "sha256-o2K/4eKq7RRmxnU84u2pVGzlZMUIvOA0gWA1jCNl07k=";

  ldflags = [
    "-s"
    "-w"
  ];

  nativeBuildInputs = [ pkgs.installShellFiles ];

  postInstall = lib.optionalString (pkgs.stdenv.buildPlatform.canExecute pkgs.stdenv.hostPlatform) ''
    installShellCompletion --cmd flate \
      --bash <($out/bin/flate completion bash) \
      --fish <($out/bin/flate completion fish) \
      --zsh <($out/bin/flate completion zsh)
  '';

  meta = {
    description = "Flate - A Flux resource inflator";
    homepage = "https://github.com/home-operations/flate";
    changelog = "https://github.com/home-operations/flate/blob/${finalAttrs.src.rev}/CHANGELOG.md";
    license = lib.licenses.agpl3Only;
    mainProgram = "flate";
  };
})
