_final: prev: {
  proton-vpn = prev.proton-vpn.overrideAttrs (_: {
    # Upstream nixpkgs exempts this app because Python calls it proton-vpn-gtk-app.
    dontCheckPythonMetadata = true;
  });
}
