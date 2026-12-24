# Contract: one owner for the issue report

`tcl-lsp.generateIssueReport` builds the issue report: one Markdown file that
records what the language server did with one document, and a JSON bundle
inside it that `tcl report --replay` can rebuild a workspace from. The server
is the only builder. `tcl report` hosts the server in-process and calls the
same command, and editor commands call it over the wire, so the report
cannot mean one thing in the terminal and another in the editor. Read this
before adding a field, a load-tree edge, or a redaction rule.

## The command

The first argument is the request object.

```json
{ "uri": "file:///w/main.tcl", "position": { "line": 11, "character": 4 },
  "minimize": "W300", "includeLibraries": false }
```

`position` (LSP, zero-based, UTF-16) is optional; with it the outputs gain
references, definition, and hover. `minimize` names a diagnostic code and
reports the file `tcl-lsp.minimizeDiagnostic` reduces it to. A `uri` that
names a directory reports on the workspace: environment and settings, an
empty load tree, no outputs. The answer is
`{ "markdown": …, "bundle": …, "notice": … }`, or `null` when the document
cannot be read.

Native clients can request `"open": true` in the request or in a second
options object. The server opens the generated Markdown through
`window/showDocument` or shows its path and returns the same bundle. The temporary file
belongs to the LSP session. Save a copy if you want to keep it after closing
the editor. The index status command supports the same option for its
JSON result.

## The bundle

Schema version 1. Keys are sorted at every level. The timestamp and index
observations can vary with the session.

| Key | Holds |
|---|---|
| `schema` | `1` |
| `generatedAt` | RFC 3339 UTC time, or `null` in the browser worker |
| `tclLsp` | `version`, `commit`, `profile` (the Cargo profile the server was built with) |
| `request` | `file` (workspace-relative), `position`, `minimize`, `includeLibraries` |
| `environment` | `dialect` (below), `environment` (`id`, `displayName`, `kind`, `provenance`), `autoPath`, `tclInstallations`, `specPacks` |
| `settings` | `effective` (the server's effective configuration for the document, less URIs and dialect fields the environment reports) and `files` (`{layer: "project", path, ini}`, `{layer: "user", ini}`) |
| `index` | Session cache observations. Native reports include effective persistence and limits, scan elapsed time, restore and miss counts, save completion, library and SpecTcl counts, and a read-only summary of the active workspace database. `diagnosticsOrigin` describes the latest cached diagnostic result for the open revision; `tcl report` pulls the file's diagnostics once it opens it, as an editor does, so its revision is always diagnosed. `restoredDiagnosticsForRevision` records whether that revision received a saved replay in this session, even after a live recalculation. The selected document's saved records are reported when available. The browser worker marks persistence unsupported. |
| `loadTree` | `nodes`, `edges`, `truncated` (below) |
| `minimized` | the reducer's answer without its `source`, or `null` |
| `outputs` | `diagnostics`, `codeLenses`, and with a position `references`, `definition`, `hover` |

### How the dialect was picked

`environment.dialect` is `{dialect, tier, evidence, checked, languageId,
inUse?}`. `checked` lists every tier the resolution passed, in order, each
`{tier, chose}`; the last is the one that chose. Tiers, strongest first:
`document` (a per-document override), `languageId`, `directive`
(`# tcl-dialect:`), `shebang`, `content` (a version guard or a content
signature), `filename`, `folder`, `session`, `ini`, `default`. A folder or
session dialect is settled to the layer it came from: `ini` when a
`.tcl-lsp.ini` or `config.ini` set it, `session` when the editor or
`tcl-lsp.setDialect` did, `default` when nothing did. `inUse` appears only
when the analysis ran under another dialect than the resolution now gives.

### The load tree

A node is `{id, kind, path, sha256, …}`:

- `workspace` — a file under the root, read and walked; carries `dialect` and
  `text`.
- `library` — a file under a library root, listed with `library`, `version`,
  and its path relative to that root; `text` only with `includeLibraries`.
- `index` — a `pkgIndex.tcl`, `tclIndex`, or `tclpkg.tcl` that resolved an
  edge, or that declares the versions a conflict offered; carries `text` so a
  replay resolves the same way.
- `binary` — a file a `load` names; listed, never read.

An edge is `{from, to, cause, written, site: {path, line, column}, outcome,
…}`. `line` and `column` count from 1, in characters. `written` is the word
as the source wrote it. `cause` is one of `source`, `packageRequire`,
`autoLoad`, `namespaceImport`, `load`, `workspaceScan`, `openDocument`.
`outcome` is `read`, `alreadyLoaded` (with `repeat`: `repeat` or `cycle`),
`listed`, `provided` (a package with no file: `interpreter`, `specPack`,
`bundled`), or `unresolved` with `reason`: `dynamicPath`, `packageNotFound`,
`versionConflict`, `outsideWorkspace`, `fileNotFound`, `namespaceNotFound`.
A `packageRequire` edge carries `package: {name, requested, exact, version,
resolution, declaredBy}`, where `resolution` is `pkgIndex`, `module`,
`manifest`, `interpreter`, `specPack`, `bundled`, or `none`.

The walk is depth-first from the named document and records each node the
first time it is reached; the Markdown tree nests a node under the edge that
first read it. It holds at most 1000 nodes: the edge that would read one
more is dropped, the walk stops, and `truncated` is set. A workspace file
is read only if its path, with `..` folded and symlinks followed, is inside
the workspace; otherwise its edge is `outsideWorkspace`. Every edge is
resolved by the resolver the analysis itself uses (`resolve_source_edge`,
`PackageResolver::select_provider`, `resolve_auto_command`,
`resolve_auto_import`), never by a second implementation.

## Redaction

After the bundle is built, one pass rewrites every string except the
verbatim ones (`text`, `written`):

1. The workspace root, as a path or a `file://` URI, becomes a relative path
   (`.` for the root itself). A target outside it uses relative `..` steps,
   unless a basis keeps its identity across replay roots. For an outside
   autoload target on the same volume as its external index,
   `targetBase: "tclIndex"` makes the target relative to the index
   directory. For a `source` or `load` target the script names by an absolute
   path, `targetBase: "written"` keeps that path, which `written` already
   carries verbatim.
2. The home directory becomes `~`. A file outside both the workspace and
   home is named `[external]/<directory number>/<name>`: an autoload index
   (`[external]/1/tclIndex`), and every `file:` URI left after the workspace
   and home rules, such as a definition or reference location, keeping any
   `#fragment`. Files in one directory share the number, links followed, so a
   definition reads as a sibling of the index that names it. Directories are
   numbered in the order the report names them, `loadTree` first, then
   `outputs`, so a replay gives the same numbers. The number says nothing
   about the path. A hash of the path would, because it can be checked against
   guesses and is the same in every report. A bare path outside both, such as
   a library directory, is kept.
3. A value whose key ends in `token`, `secret`, `password`, `passwd`,
   `apikey`, `api_key`, `credential(s)`, `privatekey` or `private_key` becomes
   `[redacted]`, as does the value of such a key in a carried `.ini` file.
4. A bundled or user spec pack lists its file names only.
5. `outputs.hover` is `{"omitted": "outsideWorkspace"}` when the definition at
   the position is in a file outside the workspace, because the hover quotes
   that file's comments and the report does not carry the file.

The cache section records the effective disable switch as a boolean. The
workspace database summary carries storage and producer metadata with paths,
database payloads, and unrelated databases excluded. `autoPath` excludes the
directories `TCLLIBPATH` contributes.

## Replay

`tcl report --replay REPORT` reads the last `json` fence under `## Bundle`
(or a bare JSON file), writes every `workspace` and `index` node's text, an
empty file for each `binary`, the project `.tcl-lsp.ini`, and the user
`config.ini` into a temporary directory, then runs `tcl report` there as a
child whose configuration and index cache directories are inside the temporary
directory. It compares the two bundles without `generatedAt`, the original
session's `index` observations, `minimized.originalLines`, and binary hashes,
and prints a unified diff (exit 1) or `no differences` (exit 0).

Where a script names one of its own workspace files by an absolute path, the
report shows where the workspace stood. The child then sees the temporary files
at that place (`LocalRequest::recorded_root`), so the path resolves as it did.
A file outside the workspace is not carried. Where the report's edge led outside
and the replay finds nothing there, `ReplayViews` leaves the edge out of the
comparison, with the answers about a definition in a file the report does not
carry, and the command names the word it skipped.

## Decision rules / contracts

1. The bundle is built in `Backend::generate_issue_report_command` and
   nowhere else; a surface that shows a report calls the command.
2. The Markdown is rendered by the server from the bundle, so it is identical
   between surfaces wherever the bundle is.
3. A file the report carries is the named one, a workspace file in its load
   tree, or an index file that resolved one of its edges. Nothing else in the
   workspace is read into the report.
4. A new edge kind resolves with the analysis's own resolver and records the
   file that made it resolvable, or a replay cannot reproduce it.
5. A new field that differs between two runs of the same report is removed in
   `replay_view`, with the reason.
6. Settings are effective values, never an editor's raw layer: an editor
   answers `workspace/configuration` with every default it knows.

## File-path anchors

- `rust/tcl-lsp-server/src/issue_report.rs` — the command, the environment and
  settings sections, outputs, `replay_view`.
- `rust/tcl-lsp-server/src/issue_report/load_tree.rs` — the walk.
- `rust/tcl-lsp-server/src/issue_report/redact.rs` — redaction and canonical
  key order.
- `rust/tcl-lsp-server/src/issue_report/markdown.rs` — rendering, and reading
  a bundle back out of a report.
- `rust/tcl-lsp-server/src/issue_report/local.rs` — the in-process host and
  `materialise`.
- `rust/tcl-lsp-server/src/dialect_choice.rs` — the tier trail.
- `rust/tcl-cli/src/commands/report.rs` — the `tcl report` verb and replay.
- `editors/vscode/src/issueReport.ts` — **Tcl: Generate Issue Report**.

## Failure modes

- References and code-lens counts can differ in a replay when files outside
  the load tree call into it: those files are not carried.
- A report made in an editor whose settings differ from the server's
  built-in defaults differs from a `tcl report` of the same file in
  `settings.effective`, and in any output those settings change.
- Asking for diagnostics of text the open buffer does not hold (the
  minimised file) analyses that text afresh: the analysis cache is keyed by
  URI and would answer for the buffer.

## Test anchors

- `rust/tcl-cli/tests/report.rs` — every edge kind and outcome, replay with
  and without differences, the `default`, `directive`, and `ini` tiers, a user
  `config.ini` with a credential, positions, `--minimize`, the workspace
  report.
- `rust/tcl-lsp-server/tests/e2e/issue_report.rs` — the stdio server and the
  in-process host give the same bundle and Markdown.
- `editors/vscode/src/test/commands.test.ts`,
  `editors/vscode/src/test/commandExecution.test.ts` — the VS Code command and
  the LSP command from the extension. The VS Code bundle for a diagnosed file
  whose dialect a directive names equals `tcl report` for the same file and
  position in every field except `generatedAt`.
- Unit tests in `issue_report.rs`, `redact.rs`, `markdown.rs`,
  `load_tree.rs`, `local.rs`, and `dialect_choice.rs`.

## Discoverability

- [design docs index](../README.md)
- [Dialect detection](dialect-detection.md)
- [Configuration precedence](config-precedence.md)
- [Issue Report (KCS)](../../kcs/features/kcs-feature-issue-report.md)
