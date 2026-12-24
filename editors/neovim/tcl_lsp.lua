-- tcl-lsp: Neovim LSP configuration
--
-- Copy this file to ~/.config/nvim/lsp/tcl_lsp.lua  (Neovim 0.11+)
-- then enable with:   vim.lsp.enable('tcl_lsp')
--
-- For older Neovim or nvim-lspconfig, see README.md.

return {
  -- Native Rust server (default). Build it with `make rust-server` (or
  -- `cargo build -p tcl-lsp-server`) and point at the binary:
  cmd = { '/path/to/tcl-lsp/target/release/tcl-lsp-server' },

  filetypes = { 'tcl', 'tcl-apl' },
  root_markers = { '.git' },
  single_file_support = true,

  on_attach = function(client, bufnr)
    local commands = {
      TclDropIndexes = { 'tcl-lsp.dropIndexes', 'Clear saved Tcl workspace and library indexes' },
      TclRebuildWorkspaceIndex = { 'tcl-lsp.rebuildWorkspaceIndex', 'Rebuild the Tcl workspace index' },
      TclIndexStatus = { 'tcl-lsp.indexStatus', 'Show Tcl index status', function()
        return { { open = true } }
      end },
      TclIssueReport = { 'tcl-lsp.generateIssueReport', 'Generate a Tcl issue report', function()
        local point = vim.lsp.util.make_position_params(0, client.offset_encoding)
        return { { open = true, uri = point.textDocument.uri, position = point.position } }
      end },
    }
    local provider = client.server_capabilities.executeCommandProvider
    for name, spec in pairs(commands) do
      local command, description, arguments = unpack(spec)
      if provider and vim.tbl_contains(provider.commands, command) then
        vim.api.nvim_buf_create_user_command(bufnr, name, function()
          local action = {
            title = description,
            command = command,
            arguments = arguments and arguments() or nil,
          }
          client:exec_cmd(action, { bufnr = bufnr }, function(err, result)
            if err then
              vim.notify(err.message, vim.log.levels.ERROR)
            elseif type(result) == 'string' then
              vim.notify(result)
            end
          end)
        end, { desc = description })
      end
    end
  end,

  settings = {
    tclLsp = {
      -- <generated: neovim-dialects>
      -- Valid dialects: bpf, expect, f5-bigip, f5-iapps, f5-irules, f5-tmsh,
      -- jim, spectcl, sslictcl, tcl8.4, tcl8.5, tcl8.6, tcl9.0, tcl9.1,
      -- cadence-eda-tcl, intel-quartus-eda-tcl, mentor-eda-tcl,
      -- microchip-libero-eda-tcl, synopsys-eda-tcl, tk, xilinx-eda-tcl
      -- </generated>
      dialect = 'tcl8.6',
      extraCommands = {},
      libraryPaths = {},
      sourceEncoding = 'auto',

      -- Opt in here or inherit the user/project configuration.
      -- workspaceScan = {
      --   persistIndex = true,
      --   cacheLimits = { maxWorkspaceMib = 512 },
      -- },

      formatting = {
        indentSize = 4,
        indentStyle = 'spaces',   -- spaces | tabs
        braceStyle = 'k_and_r',
        maxLineLength = 120,
      },
    },
  },
}
