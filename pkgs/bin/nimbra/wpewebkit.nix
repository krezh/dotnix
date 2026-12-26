{
  lib,
  pkgs,
}:
pkgs.clangStdenv.mkDerivation (finalAttrs: {
  pname = "wpewebkit";
  version = "2.54.5";

  src = pkgs.fetchurl {
    url = "https://wpewebkit.org/releases/wpewebkit-${finalAttrs.version}.tar.xz";
    hash = "sha256-+bi60Z0oc6WkM7LWmHcxmtHZEMsQ/OfTXirorEL293w=";
  };

  outputs = [
    "out"
    "dev"
  ];

  patches = [
    (pkgs.replaceVars "${pkgs.path}/pkgs/by-name/we/webkitgtk_6_0/fix-bubblewrap-paths.patch" {
      inherit (builtins) storeDir;
      inherit (pkgs.addDriverRunpath) driverLink;
    })
  ];

  postPatch = ''
    patchShebangs .
  '';

  nativeBuildInputs = with pkgs; [
    cmake
    gettext
    glib
    gperf
    ninja
    perl
    pkg-config
    python3
    ruby
    unifdef
  ];

  buildInputs = with pkgs; [
    at-spi2-core
    enchant
    expat
    fontconfig
    freetype
    harfbuzzFull
    icu
    lcms2
    libGL
    libavif
    libdrm
    libepoxy
    libgbm
    libgcrypt
    libgpg-error
    libjpeg
    libpng
    libseccomp
    libtasn1
    libwebp
    libxkbcommon
    libxml2
    sqlite
    woff2
    zlib
  ];

  propagatedBuildInputs = with pkgs; [
    glib
    libsoup_3
  ];

  cmakeFlags = [
    (lib.cmakeFeature "PORT" "WPE")
    (lib.cmakeFeature "BWRAP_EXECUTABLE" (lib.getExe pkgs.bubblewrap))
    (lib.cmakeFeature "DBUS_PROXY_EXECUTABLE" (lib.getExe pkgs.xdg-dbus-proxy))
  ]
  ++ map (flag: lib.cmakeBool flag true) [
    "ENABLE_BUBBLEWRAP_SANDBOX"
    "ENABLE_SPELLCHECK"
    "ENABLE_WPE_PLATFORM"
    "ENABLE_WPE_PLATFORM_HEADLESS"
    "USE_ATK"
    "USE_AVIF"
    "USE_GBM"
    "USE_LCMS"
    "USE_LIBDRM"
    "USE_WOFF2"
  ]
  ++ map (flag: lib.cmakeBool flag false) [
    "ENABLE_API_TESTS"
    "ENABLE_COG"
    "ENABLE_DOCUMENTATION"
    "ENABLE_ENCRYPTED_MEDIA"
    "ENABLE_GAMEPAD"
    "ENABLE_INTROSPECTION"
    "ENABLE_JOURNALD_LOG"
    "ENABLE_MEDIA_RECORDER"
    "ENABLE_MEDIA_STREAM"
    "ENABLE_MINIBROWSER"
    "ENABLE_PDFJS"
    "ENABLE_SPEECH_SYNTHESIS"
    "ENABLE_VIDEO"
    "ENABLE_WEBDRIVER"
    "ENABLE_WEB_AUDIO"
    "ENABLE_WEB_CODECS"
    "ENABLE_WEB_RTC"
    "ENABLE_WPE_1_1_API"
    "ENABLE_WPE_LEGACY_API"
    "ENABLE_WPE_PLATFORM_DRM"
    "ENABLE_WPE_PLATFORM_WAYLAND"
    "ENABLE_WPE_QT_API"
    "ENABLE_XSLT"
    "USE_FLITE"
    "USE_GSTREAMER"
    "USE_JPEGXL"
    "USE_LIBBACKTRACE"
    "USE_LIBHYPHEN"
    "USE_SYSPROF_CAPTURE"
    "USE_SYSTEM_UNIFDEF"
  ];

  requiredSystemFeatures = [ "big-parallel" ];

  meta = {
    description = "Web content rendering engine, WPE port";
    homepage = "https://wpewebkit.org";
    license = lib.licenses.bsd2;
    platforms = [ "x86_64-linux" ];
  };
})
