{
  flake.modules.homeManager.umbriel =
    {
      pkgs,
      config,
      lib,
      osConfig,
      ...
    }:
    let
      spawn = command: "spawn ${command}";
      spawnFloating = command: "spawn-floating ${command}";
      noRepeat = action: {
        inherit action;
        repeat = false;
      };
      locked = action: {
        inherit action;
        allow_when_locked = true;
      };
      lockedNoRepeat = action: locked action // { repeat = false; };
      run = command: noRepeat (spawn command);
      runFloating = command: noRepeat (spawnFloating command);

      term = lib.getExe config.homeModules.monstar.package;
      chomp = lib.getExe pkgs.chomp;
      fileManager = lib.getExe config.programs.luciole.package;
      passwords = lib.getExe pkgs.proton-pass;
      sysMonitor = lib.getExe pkgs.resources;
      lock = "${lib.getExe config.homeModules.island.package} lock --grace 0";
      shell = "${lib.getExe config.homeModules.island.package} ctl";
      mail = lib.getExe pkgs.protonmail-desktop;
      audioControl = "${lib.getExe pkgs.pwvucontrol} --tab 4";
      audioSwitch = lib.getExe osConfig.nixosModules.wireplumber.audioSwitching.package;
      wpctl = lib.getExe' pkgs.wireplumber "wpctl";
      playerctl = lib.getExe pkgs.playerctl;

      workspaceKey = index: if index == 10 then "0" else toString index;
      workspaceBinds = lib.listToAttrs (
        lib.concatMap (index: [
          {
            name = "Mod+${workspaceKey index}";
            value = "workspace-switch ${toString index} --create";
          }
          {
            name = "Mod+Shift+${workspaceKey index}";
            value = "column-move-to-workspace ${toString index} --create";
          }
        ]) (lib.range 1 10)
      );
    in
    {
      programs.umbriel.settings.keybinds = {
        "Mod+Escape" = run "${shell} toggle session";
        "Mod+L" = run lock;
        "Mod+R" = run "${shell} toggle launcher";
        "Mod+N" = run "${shell} toggle notifications";
        "Mod+Shift+N" = run "${shell} clear";
        "Mod+C" = run "${shell} toggle ai chat";
        "Mod+U" = run "${shell} toggle molt";
        "Mod+B" = run "${shell} toggle which-key browser";
        "Mod+E" = run fileManager;
        "Mod+P" = run passwords;
        "Mod+Return" = run term;
        "Mod+Shift+Return" = runFloating term;
        "Ctrl+Shift+Escape" = runFloating sysMonitor;
        "Mod+V" = run "${shell} toggle clipboard";
        "Mod+G" = runFloating audioControl;
        "Mod+M" = run mail;
        "Mod+Shift+R" = "config-reload";
        "Mod+A" = run "${audioSwitch} toggle";
        "Mod+S" = run chomp;
        "Mod+Shift+S" = run "${chomp} --replay save";
        "Alt+Print" = run "${chomp} --mode image-window";
        "Mod+K" = run "${shell} toggle keybinds";
        "Mod+I" = run "${shell} reach toggle";

        "Alt+Tab" = run "${shell} open switcher next";
        "Alt+Shift+Tab" = run "${shell} open switcher prev";
        "Alt+Grave" = run "${shell} open switcher same";

        "Mod+Q" = noRepeat "window-close";
        "Mod+Shift+Q" = noRepeat "window-kill";
        "Mod+D" = "window-toggle-floating";
        "Mod+F" = "window-toggle-maximize";
        "Mod+Shift+F" = "window-toggle-fullscreen";
        "Mod+W" = noRepeat "scratchpad-toggle";
        "Mod+Shift+W" = noRepeat "window-move-to-scratchpad";

        "Mod+Shift+C" = "column-center";
        "Mod+T" = "column-toggle-tabbed";
        "Mod+J" = "window-consume-left";
        "Mod+Shift+J" = "window-consume-or-expel-right";
        "Mod+Shift+D" = "window-cycle-primary-extent";
        "Mod+Shift+H" = "window-set-secondary-extent 1.0";

        "Mod+Ctrl+Shift+E" = noRepeat "session-quit skip-confirmation";
        "Mod+Shift+P" = noRepeat "dpms-off";
        "Mod+Shift+I" = {
          action = "shortcuts-inhibit-toggle";
          allow_when_inhibited = true;
          repeat = false;
        };

        "Mod+Left" = "window-focus-left";
        "Mod+Right" = "window-focus-right";
        "Mod+Up" = "window-focus-up";
        "Mod+Down" = "window-focus-down";

        "Mod+Shift+Left" = "column-move-left";
        "Mod+Shift+Right" = "column-move-right";
        "Mod+Shift+Up" = "window-move-up";
        "Mod+Shift+Down" = "window-move-down";

        "Mod+Ctrl+Left" = "output-focus-left";
        "Mod+Ctrl+Right" = "output-focus-right";
        "Mod+Ctrl+Up" = "output-focus-up";
        "Mod+Ctrl+Down" = "output-focus-down";
        "Mod+Ctrl+Shift+Left" = "column-move-to-output-left";
        "Mod+Ctrl+Shift+Right" = "column-move-to-output-right";
        "Mod+Ctrl+Shift+Up" = "column-move-to-output-up";
        "Mod+Ctrl+Shift+Down" = "column-move-to-output-down";

        "Mod+Minus" = "window-modify-primary-extent -0.1";
        "Mod+Equal" = "window-modify-primary-extent +0.1";
        "Mod+Shift+Minus" = "window-modify-secondary-extent -0.1";
        "Mod+Shift+Equal" = "window-modify-secondary-extent +0.1";
        "Mod+BracketLeft" = "window-consume-or-expel-left";
        "Mod+BracketRight" = "window-consume-or-expel-right";
        "Mod+Comma" = "window-consume-left";
        "Mod+Period" = "window-consume-right";
        "Mod+Alt+Up" = "workspace-move-up";
        "Mod+Alt+Down" = "workspace-move-down";
        "Mod+Home" = "column-focus-first";
        "Mod+End" = "column-focus-last";
        "Mod+Shift+Home" = "column-move-to-first";
        "Mod+Shift+End" = "column-move-to-last";
        "Mod+Tab" = noRepeat "overview-toggle";

        "XF86AudioMute" = lockedNoRepeat (spawn "${wpctl} set-mute @DEFAULT_AUDIO_SINK@ toggle");
        "XF86AudioPlay" = lockedNoRepeat (spawn "${playerctl} play-pause");
        "XF86AudioPrev" = lockedNoRepeat (spawn "${playerctl} previous");
        "XF86AudioNext" = lockedNoRepeat (spawn "${playerctl} next");
        "XF86AudioRaiseVolume" = locked (spawn "${wpctl} set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%+");
        "XF86AudioLowerVolume" = locked (spawn "${wpctl} set-volume -l 1.0 @DEFAULT_AUDIO_SINK@ 5%-");
        "XF86MonBrightnessUp" = locked (spawn "${shell} brightness focused up");
        "XF86MonBrightnessDown" = locked (spawn "${shell} brightness focused down");

        "Mod+MouseMiddle" = "layout-scroll-drag";
        "Mod+WheelDown" = {
          action = "workspace-next";
          cooldown_ms = 150;
        };
        "Mod+WheelUp" = {
          action = "workspace-previous";
          cooldown_ms = 150;
        };
      }
      // workspaceBinds;
    };
}
