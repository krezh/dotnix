{
  flake.modules.nixos.jotunheim =
    { config, ... }:
    {
      sops.secrets."gotify/zedToken".sopsFile = ../secrets.sops.yaml;

      services.zfs.zed.settings = {
        ZED_GOTIFY_URL = "https://gotify.plexuz.xyz";
        ZED_GOTIFY_APPTOKEN = "$(cat ${config.sops.secrets."gotify/zedToken".path})";
        ZED_NOTIFY_INTERVAL_SECS = 3600;
      };
    };
}
