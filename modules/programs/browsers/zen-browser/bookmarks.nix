{
  flake.modules.homeManager.browsers =
    { config, ... }:
    {
      programs.zen-browser.profiles.${config.home.username} = {
        pinsForce = true;
        pins = {
          "ProtonMail" = {
            url = "https://mail.proton.me";
            position = 102;
            isEssential = true;
          };
          "Pushover" = {
            url = "https://client.pushover.net/";
            position = 103;
            isEssential = true;
          };
          "AlertManager" = {
            url = "https://alertmanager.plexuz.xyz";
            position = 104;
            isEssential = true;
          };
          "Gotify" = {
            url = "https://gotify.plexuz.xyz";
            position = 105;
            isEssential = true;
          };
          "ChatGPT" = {
            url = "https://chatgpt.com/";
            position = 106;
            isEssential = true;
          };
          "Claude" = {
            url = "https://claude.ai";
            position = 106;
            isEssential = true;
          };
          "gemini" = {
            url = "https://gemini.google.com";
            position = 107;
            isEssential = true;
          };
          "Kagi Assistant" = {
            url = "https://kagi.com/assistant";
            position = 108;
            isEssential = true;
          };
          "NixSearch" = {
            url = "https://nixsearch.thekoppe.com/";
            position = 109;
            isEssential = true;
          };
        };
      };
    };
}
