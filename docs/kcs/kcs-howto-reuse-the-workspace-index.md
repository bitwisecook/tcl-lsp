# How do I reuse the workspace index across editor restarts?

> **Audience:** Developers using Tcl LSP in a desktop editor.

Enable **Workspace Scan: Persist Index** in VS Code or **Reuse index across
restarts** in JetBrains. The setting is off by default.
In a multi-root session, a project that explicitly turns it off disables
persistence for the session.

For any editor using the native language server, add this to your user
`config.ini` or the project's `.tcl-lsp.ini`.

```ini
[workspaceScan]
persist_index = true
```

The editor key is `tclLsp.workspaceScan.persistIndex`. In Zed, open the
user or project settings and set it under the Tcl language server.

```json
{
  "lsp": {
    "tcl-lsp": {
      "settings": {
        "tclLsp": {
          "workspaceScan": { "persistIndex": true }
        }
      }
    }
  }
}
```

The server checks the current files on each start. It reuses facts from
unchanged files and analyses changed or newly added files. Projects using
the same library installation share its saved facts. Tcl's package resolver
still selects a version for each requirement. The server saves available
facts in the background when editor activity allows.
After an editor or server crash, the server validates the last committed
index against disk and reanalyses any files whose saved facts are missing or
out of date. Unsaved editor text stays in the live session.

## Clear or rebuild indexes

**Clear Saved Indexes** clears the native server's saved workspace and library
indexes in the configured user cache, including indexes shared by other
projects. The current session can keep using its in-memory index. Later edits,
scans, and library loads can save fresh facts if persistence is enabled.

**Rebuild Workspace Index** rescans the current workspace from source, refreshes
package discovery, removes entries for deleted files, and preserves unsaved
buffers. If persistence is enabled, the server saves the rebuilt index in
batches during idle time. If the session ends before saving finishes, the
next startup analyses files whose saved facts are missing.

| Editor | Where to run the commands |
| --- | --- |
| VS Code | Open the Command Palette and search for **Tcl: Clear Saved Indexes** or **Tcl: Rebuild Workspace Index**. VS Code for the Web offers rebuild for its synced workspace files. |
| JetBrains | Use Find Action and search for **Clear Saved Tcl Indexes** or **Rebuild Tcl Workspace Index**. |
| Sublime Text | With a Tcl file open, use **Tcl: Clear Saved Indexes** or **Tcl: Rebuild Workspace Index** in the Command Palette. |
| Neovim | With the bundled Tcl LSP configuration, run `:TclDropIndexes` or `:TclRebuildWorkspaceIndex` in a Tcl buffer. |
| Helix | In versions with `:lsp-workspace-command`, pass `tcl-lsp.dropIndexes` or `tcl-lsp.rebuildWorkspaceIndex` from a Tcl buffer. |
| Zed | Run `tcl index --drop` in the integrated terminal to clear saved indexes. To force a fresh scan, clear the cache and use **editor: restart language server** in a Tcl buffer. |

Other LSP clients can invoke `tcl-lsp.dropIndexes` and
`tcl-lsp.rebuildWorkspaceIndex` through `workspace/executeCommand` with an empty
argument list. Run `tcl index status` to inspect the cache or `tcl index --drop`
to clear it from a terminal.

![The index status before and after clearing the saved facts](../screenshots/workspace-index-cli.png)

![Rebuild Workspace Index in the VS Code Command Palette](../screenshots/workspace-index-vscode.png)

`TCL_LSP_INDEX_CACHE_DISABLE=1` disables reuse for the server process.
`TCL_LSP_INDEX_CACHE_DIR` overrides the index directory for the server and
the CLI. Both commands need the same value to report or clear that directory.
