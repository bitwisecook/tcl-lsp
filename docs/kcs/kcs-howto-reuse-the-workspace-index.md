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
| VS Code | The **Tcl** commands in the Command Palette include **Show Index Status**, **Clear Saved Indexes**, **Rebuild Workspace Index**, and **Generate Issue Report**. VS Code for the Web offers rebuild for synced files and issue reports. |
| JetBrains | Use Find Action for **Show Tcl Index Status**, **Clear Saved Tcl Indexes**, **Rebuild Tcl Workspace Index**, and **Generate Tcl Issue Report**. |
| Sublime Text | Open the Command Palette in a Tcl buffer and search for **Tcl** to show index status, clear or rebuild indexes, or generate a report. |
| Neovim | Use `:TclIndexStatus`, `:TclDropIndexes`, `:TclRebuildWorkspaceIndex`, or `:TclIssueReport` in a Tcl buffer with the bundled configuration. |
| Helix | Enable `indexCodeActions` and open the Code action menu with `Space a`. [Helix setup](../../editors/helix/README.md#saved-indexes) |
| Zed | Open **editor: toggle code actions** in a Tcl buffer. Choose index status, clear, rebuild, or issue report. |
| Emacs | Enable `indexCodeActions` and run `M-x eglot-code-actions` or `M-x lsp-execute-code-action`. [Emacs setup](../../editors/emacs/README.md#saved-indexes) |

Other LSP clients can invoke `tcl-lsp.dropIndexes` and
`tcl-lsp.rebuildWorkspaceIndex` through `workspace/executeCommand` with an empty
argument list. For a live view, invoke `tcl-lsp.indexStatus` or
`tcl-lsp.generateIssueReport`. The report takes the Tcl document's URI.
Clients with `window/showDocument` can set `open` to open the returned
JSON status or Markdown report in the editor.

Run `tcl index` to see the cache directory, saved workspaces,
libraries and package versions, artifact sources, record counts, and size on
disk. Run `tcl index --drop` to clear the saved indexes from a terminal.

Copy a database path from that overview and pass it to `tcl index --database PATH`.
The `files` subcommand lists indexed files, `explain FILE` shows the
record's content fingerprint, inputs and dependency probes, and `show ::NAME`
looks up a qualified definition. `dump --table facts` emits the saved facts as
JSON lines. Use `dump --table contexts` for the stored analysis inputs or
`dump --table artifacts` for artifact IDs and sizes. These read commands also
work across all databases if you omit `--database`.

Run `tcl index serve` and open the loopback address it prints. The browser
explorer has no sign-in. Use `/` to search, and Command-Shift-P or
Ctrl-Shift-P for commands. Open **Related items** for all links from the
current record, or follow a link beside its field. For example, a saved
package declaration opens its indexed `pkgIndex.tcl`, and a diagnostic's
saved URI opens the corresponding file record. Use **#** beside a field to
link to that exact property. The link opens its parent branches, including
the relevant page of a long list. Use the browser's Back command to return.
The **Eviction** panel shows the applied retention score and its inputs.
Compiled SpecTcl and TclVM records use the compiler explorer's disassembly
pane. **Validate source** checks the selected record's saved disk inputs or
embedded bootstrap. **Drop record** removes the selected cache entry and fences
queued writes. Use the same records from the terminal with `tcl index tui`
when the CLI was built with `--features tui`. Press F2 for commands and `t`
to focus the record tree. Use the arrow keys to navigate, Enter to expand a
branch or follow its marked link, Page Up and Page Down to scroll a long
value, and Escape to return to the list. Press `l` for all related items and
Backspace to return to the originating field. Press `a` on a compiled
record to browse instructions and read the disassembly.

Pass `record TABLE KEY` or `validate TABLE KEY` to `tcl index --database PATH`
to get the same details in JSON. The tables are `files`, `contexts` and
`artifacts`.

Prebuild libraries with `tcl index build "/opt/tcl/lib/tcl8.6 {/opt/Tk Install/lib/tk8.6}"`.
Pass separate directories or one quoted Tcl list. With no arguments the
command uses `TCL_LIBRARY`. Use `--server PATH` if the language server used by
your editor is installed elsewhere. The build prints the database path and
whether each file was restored or rebuilt. It uses bundled and user SpecTcl
packs and user configuration. Use `--dialect NAME` to override the default
dialect. The editor uses a prebuilt row when its source and analysis inputs
match and its workspace has persistence enabled.

Run `tcl index info` to see the language server version, Git revision, target,
build profile, compiler, executable identity and runtime platform recorded for
each database. Older databases without this record report a null producer.
The command reports the storage format version and, for compiled artifacts,
the artifact family's format version. It identifies the workspace roots,
library directory and declared package versions, or SpecTcl source file and
vocabulary version.

When persistence is enabled, the server also saves evaluated SpecTcl
registrations. Use `tcl index dump --table artifacts` to list those records
and `tcl index verify` to check their integrity. Clear Saved Indexes drops the
workspace, library, and SpecTcl caches. Rebuild Workspace Index re-evaluates
the current SpecTcl packs and rebuilds the workspace.

![The index status before and after clearing the saved facts](../screenshots/workspace-index-cli.png)

![Rebuild Workspace Index in the VS Code Command Palette](../screenshots/workspace-index-vscode.png)

![A VM warmup record, its eviction score, and the saved Tcl disassembly in the index explorer](../screenshots/workspace-index-explorer.png)

![A saved Tk package declaration linking from workspace discovery to the library index](../screenshots/workspace-index-relationships.png)

`TCL_LSP_INDEX_CACHE_DISABLE=1` disables reuse for the server process.
`TCL_LSP_INDEX_CACHE_DIR` overrides the index directory for the server and
the CLI. Both use the same path to build, inspect or clear indexes. The default
is `$XDG_CACHE_HOME/tcl-lsp/index` when set. Otherwise it is
`~/.cache/tcl-lsp/index` on Linux, `~/Library/Caches/tcl-lsp/index` on macOS, and
`%LOCALAPPDATA%/tcl-lsp/Cache/index` on Windows. Each build has `ws/`, `lib/`,
and `artifacts/` directories for workspace indexes, library indexes, and
compiled artifacts. Filenames start with a workspace, library, or SpecTcl
source name, followed by its stable identity hash.

## Set cache limits

Set `tclLsp.workspaceScan.cacheLimits` in the editor, or use this section
in the user `config.ini` or project `.tcl-lsp.ini`. In JetBrains, the
**Index Cache Limits** section is under **Settings → Tools → Tcl Language
Server**. Set individual limits to 0 there to inherit from the config file.

```ini
[workspaceScan.cacheLimits]
max_pending_rows = 16384
max_builds = 3
max_workspace_databases = 64
max_workspace_mib = 512
max_library_databases = 32
max_library_mib = 256
max_artifact_databases = 256
max_artifact_mib = 256
```

These are the defaults. The camelCase names used by editor settings are
`maxPendingRows`, `maxBuilds`, `maxWorkspaceDatabases`, `maxWorkspaceMib`,
`maxLibraryDatabases`, `maxLibraryMib`,
`maxArtifactDatabases`, and `maxArtifactMib`. Settings merge key by key.
The primary project takes precedence over the editor and user file. Limits
apply to the session. The server applies retention during idle maintenance
and preserves databases held open by another process.
`tcl-lsp.indexStatus` reports the effective values in its `limits` field.
