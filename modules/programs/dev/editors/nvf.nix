{ inputs, ... }:
{
  flake.modules.homeManager.editors.imports = [
    inputs.nvf.homeModules.default
    (
      { lib, pkgs, ... }:
      {
        programs.nvf.settings.vim.lsp.servers.nib = {
          cmd = [
            (lib.getExe inputs.nib.packages.${pkgs.stdenv.hostPlatform.system}.default)
            "lsp"
          ];
          filetypes = [ "nix" ];
          root_markers = [
            ".nib.toml"
            ".nib"
            "flake.nix"
            ".git"
          ];
        };
      }
    )
  ];

  flake.modules.homeManager.editors.programs.nvf = {
    enable = true;
    defaultEditor = true;
    settings = {
      vim = {
        viAlias = true;
        vimAlias = true;
        lsp.enable = true;
        filetree.neo-tree.enable = true;
        languages = {
          enableFormat = true;
          enableTreesitter = true;
          enableExtraDiagnostics = false;
          nix = {
            enable = true;
            lsp = {
              enable = true;
              servers = [ "nixd" ];
            };
            format = {
              enable = true;
              type = [ "nixfmt" ];
            };
          };
          markdown.enable = true;
          go.enable = true;
          bash.enable = true;
        };
        visuals = {
          nvim-web-devicons.enable = true;
          nvim-scrollbar.enable = true;
          cinnamon-nvim.enable = true;
          fidget-nvim.enable = true;
          highlight-undo.enable = true;
          indent-blankline.enable = true;
          nvim-cursorline = {
            enable = true;
            setupOpts.line_timeout = 0;
          };
        };
        statusline.lualine = {
          enable = true;
          setupOpts.options.theme = "catppuccin";
          integrations.breadcrumbs = {
            nvim-navic.enable = true;
            navbuddy.enable = true;
          };
        };
        theme = {
          enable = true;
          default = "catppuccin";
          themes.catppuccin = {
            enable = true;
            setupOpts = {
              style = "mocha";
              transparent = true;
            };
          };
        };
        autopairs.nvim-autopairs.enable = true;
        autocomplete.nvim-cmp.enable = true;
        tabline.nvimBufferline.enable = true;
        treesitter.context.enable = true;
        binds = {
          whichKey.enable = true;
          cheatsheet.enable = true;
        };
        telescope.enable = true;
        git = {
          enable = true;
          gitsigns.enable = true;
          gitsigns.codeActions.enable = false;
        };
        dashboard = {
          dashboard-nvim.enable = true;
          alpha.enable = true;
        };
        notify.nvim-notify.enable = true;
        ui = {
          borders.enable = true;
          noice.enable = true;
          colorizer.enable = true;
          illuminate.enable = true;
          fastaction.enable = true;
        };
        comments.comment-nvim.enable = true;
      };
    };
  };
}
