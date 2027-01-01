{
  flake.modules.nixos.jotunheim =
    { config, ... }:
    {
      sops.secrets."cloudflare/dnsToken".sopsFile = ../secrets.sops.yaml;

      security.acme = {
        acceptTerms = true;
        certs."int.plexuz.xyz" = {
          domain = "*.int.plexuz.xyz";
          extraDomainNames = [
            "*.fast.plexuz.xyz"
            "scrutiny.plexuz.xyz"
          ];
          dnsProvider = "cloudflare";
          credentialFiles.CF_DNS_API_TOKEN_FILE = config.sops.secrets."cloudflare/dnsToken".path;
          inherit (config.services.nginx) group;
          reloadServices = [ "nginx.service" ];
        };
      };

      services.nginx.enable = true;

      networking.firewall.allowedTCPPorts = [
        80
        443
      ];
    };
}
