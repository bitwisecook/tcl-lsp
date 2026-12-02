-- tcl-lsp — a language server and toolchain for Tcl
-- Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
--
-- This program is free software: you can redistribute it and/or modify
-- it under the terms of the GNU Affero General Public License as published by
-- the Free Software Foundation, either version 3 of the License, or
-- (at your option) any later version.
--
-- This program is distributed in the hope that it will be useful,
-- but WITHOUT ANY WARRANTY; without even the implied warranty of
-- MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
-- GNU Affero General Public License for more details.
--
-- You should have received a copy of the GNU Affero General Public License
-- along with this program.  If not, see <https://www.gnu.org/licenses/>.
--
-- SPDX-License-Identifier: AGPL-3.0-or-later

local M = {}
local workspace_config

function M.setup(schemes)
  schemes = schemes or { 'fugitive', 'diffview' }
  workspace_config = workspace_config or vim.lsp.config.tcl_lsp

  local function is_review_buffer(buf)
    local scheme = vim.uri_from_bufnr(buf):match('^([%a][%w+.-]*)://')
    local options = vim.bo[buf]
    return scheme ~= nil and scheme ~= 'file' and vim.tbl_contains(schemes, scheme)
      and (options.readonly or not options.modifiable)
  end

  vim.lsp.config('tcl_lsp', {
    root_dir = function(buf, on_dir)
      -- Fugitive revisions can have an empty buftype, like working files.
      if is_review_buffer(buf) then
        return
      end
      local root_dir = workspace_config.root_dir
      if type(root_dir) == 'function' then
        root_dir(buf, on_dir)
      else
        on_dir(root_dir)
      end
    end,
  })

  local group = vim.api.nvim_create_augroup('TclLspReview', { clear = true })
  vim.api.nvim_create_autocmd('FileType', {
    group = group,
    pattern = { 'tcl', 'tcl-apl' },
    callback = function(event)
      -- Review plugins can detect the filetype before restoring 'nomodifiable'.
      vim.schedule(function()
        local buf = event.buf
        if not vim.api.nvim_buf_is_loaded(buf) or not is_review_buffer(buf) then
          return
        end

        local config = vim.lsp.config.tcl_lsp
        vim.lsp.start({
          name = 'tcl_lsp_review',
          cmd = config.cmd,
          cmd_cwd = config.cmd_cwd,
          cmd_env = config.cmd_env,
          settings = config.settings,
          handlers = {
            ['textDocument/publishDiagnostics'] = function() end,
          },
          on_init = function(client)
            -- One rootless client serves the review buffers. Expose only the
            -- features that are useful there, so revisions cannot be offered
            -- as navigation or edit targets by this client.
            local capabilities = client.server_capabilities
            client.server_capabilities = {
              textDocumentSync = capabilities.textDocumentSync,
              semanticTokensProvider = capabilities.semanticTokensProvider,
              hoverProvider = capabilities.hoverProvider,
            }
          end,
        }, { bufnr = buf })
      end)
    end,
  })
end

return M
