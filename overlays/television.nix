# Match upstream nixpkgs until the lock file includes the Cargo output path fix.
_final: prev: {
  television = prev.television.overrideAttrs (old: {
    postInstall =
      builtins.replaceStrings
        [ "${prev.stdenv.hostPlatform.rust.cargoShortTarget}/assets/tv.1" ]
        [ "${prev.stdenv.hostPlatform.rust.cargoShortTarget}/release/assets/tv.1" ]
        old.postInstall;
  });
}
