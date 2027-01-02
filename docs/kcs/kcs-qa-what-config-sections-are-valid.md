# KCS: What sections and keys are valid in tcl-lsp config files?

> **Audience:** User
> **Type:** Q&A

## Applies to

all-editors, tcl-lsp-cli

## Question

What sections can I put in `config.ini` or `.tcl-lsp.ini`, what keys
does each section accept, and what values are valid?

## Answer

Both the global `config.ini` and the project `.tcl-lsp.ini` use the
same INI schema. Every section below works in either file except the
two location-specific ones, `[global]` and `[project]`. Any section or
key the parser does not know is silently ignored, so a typo turns into
a no-op rather than an error — check your config takes effect after
editing.

Keys inside INI sections are **snake_case** (`indent_size`,
`line_length`). The same settings exposed through editor settings
use **camelCase** (`indentSize`, `lineLength`); the server converts
between the two automatically.

### `[global]` (only in `config.ini`)

Top-level settings that have no other natural section. Only honoured
when this section appears in the **global** XDG `config.ini`; a
`[global]` section in `.tcl-lsp.ini` is logged and ignored.

- `dialect` — default dialect for files that have no per-file hint.
  Any dialect name the tools accept — `tcl8.4` through `tcl9.1`,
  `f5-irules`, `f5-iapps`, `f5-tmsh`, `f5-bigip`, `jim`, `expect`, and
  the tool environments (`tk` and the EDA shells, or an alias such as
  `vivado`). `tcl diag --help` prints the current list, as does
  [docs/generated/environments.md](../generated/environments.md).
- `extraCommands` — comma- or newline-separated list of extra Tcl
  command names the analyser should recognise.
- `libraryPaths` — one path per line, or comma-separated for one-line
  values. Extra directories for the package and source resolver.
- `entryPoints` — one path per line, or comma-separated for one-line
  values, relative to the folder root (or absolute). The project's
  "main" files that run the `package require`s and `source` the rest.
  When set, every file inherits these entries' `package require`s for
  the missing-`package require` check
  ([W120](codes/kcs-diagnostic-w120-missing-package-require.md)), and
  the automatic `source`-graph inheritance is turned off. Most useful
  in `.tcl-lsp.ini` (`[project]`).

### `[project]` (only in `.tcl-lsp.ini`)

Exactly the same keys as `[global]`, but only honoured when the
section appears in the **project** `.tcl-lsp.ini`. A `[project]`
section in `config.ini` is logged and ignored.

The two section names are deliberately different so that copying a
file between locations does not silently change which precedence
layer the values occupy — see
[kcs-qa-how-tcl-lsp-loads-configuration.md](kcs-qa-how-tcl-lsp-loads-configuration.md)
for the location-based safeguard this mirrors.

### `[diagnostics]`

Controls which diagnostic codes the analyser reports.

- `disabled` — comma- or whitespace-separated list of codes to turn
  off. Codes come from the **E**, **W**, **S**, **T**, **IRULE**,
  **IAPP**, **BIGIP**, **TK**, and **XC** families. The full
  per-code catalogue lives under
  [`docs/kcs/codes/`](codes/README.md).
- `<CODE>` — boolean, one key per code (`W242 = true`, `W111 = false`).
  Turns that one code on or off; wins over `disabled` in the same file,
  and a higher-priority file's `true` turns back on what a lower one
  disabled.
- `generic_variable_patterns` — one regex per line, matched
  case-insensitively against bare `static::` variable names. Use
  this to recognise project-specific globals such as `dbg_level`.
- `exclude` — one glob pattern per line (not comma-separated, because
  `{a,b}` alternation already uses commas). Suppresses every
  diagnostic for a matching file; navigation, hover, and formatting
  are unaffected. A pattern with a `/` matches relative to the
  workspace folder root; a pattern with no `/` matches the file name
  at any depth. See
  [how do I turn off all diagnostics for certain files?](kcs-howto-exclude-files-from-diagnostics.md).

### `[diagnosticSeverity]`

Overrides the severity a code is reported at. Every key is a
diagnostic code, so there is no fixed key list; each value is
`default`, `error`, `warning`, `information`, or `hint`.

```ini
[diagnosticSeverity]
W112 = hint
E002 = error
```

### `[optimiser]`

Controls the optimiser pipeline.

- `enabled` — boolean. Turn the optimiser off entirely.
- `profile` — one of `off`, `readability`, `standard`, `full`,
  `aggressive`. Picks the default set of optimisations.
- `disabled` — comma- or whitespace-separated list of O-codes to turn
  off, on top of the profile.
- `<CODE>` — boolean, one key per O-code (`O106 = true`). Turns that
  one rule on or off over the profile; wins over `disabled` in the same
  file.

### `[shimmer]`

Controls the [shimmer](../GLOSSARY.md#shimmer) analyser.

- `enabled` — boolean.

### `[xcDiagnostics]`

Controls iRule-to-F5-XC (cross-compilation) diagnostics. Only
relevant if you target F5 XC.

- `enabled` — boolean.

### `[features]`

One boolean toggle per LSP feature. Setting a key to `false` makes
the server stop advertising or running that feature. Valid keys:
`hover`, `completion`, `diagnostics`, `semanticTokens`,
`codeActions`, `definition`, `references`, `documentSymbols`,
`folding`, `rename`, `signatureHelp`, `workspaceSymbols`,
`inlayTypeHints`, `inlayParameterHints`, `callHierarchy`,
`documentLinks`, `selectionRange`, `documentHighlight`, `codeLens`,
`workspaceFileOps`, `willSaveWaitUntil`, `implementation`,
`typeDefinition`, `declaration`, `linkedEditingRange`,
`crossFileResolution`.

Four are opt-in and off until you set them: `inlayTypeHints`,
`inlayParameterHints`, `willSaveWaitUntil`, and
`crossFileResolution`.

### `[signatureHelp]`

Controls selective suppression without disabling signature help globally:

- `disabled_commands` — comma- or whitespace-separated built-in command names. For example, `set, incr` suppresses those built-in signatures while retaining `format` and user-defined proc signatures. Names are case-sensitive and use the shared Tcl qualified-name resolver (so `set`, `::set`, and equivalent separator spellings resolve to the same registry key).

Delivery-model changes are not configuration toggles: diagnostics use push
publication, while pull requests are supported only when a client requests
them directly.

`crossFileResolution` (default off) enables the broader, bare-name
workspace inference for W123. Exact cross-file command candidates are already
resolved by default, using the same C Tcl lookup order as navigation, and can
therefore also report cross-file E002/E003 arity errors. Enable this setting
only when your workspace is intentionally one program and you want a bare
name to match a definition in another namespace. It is independent of
`[xcDiagnostics]` above — that section is F5 XC Migration-specific and has no
effect on plain Tcl projects.

### `[formatting]`

Controls the formatter. The keys an INI file can set are:

- `indent_size` — integer, 1–16.
- `indent_style` — `spaces` or `tabs`.
- `continuation_indent` — integer, 1–16.
- `brace_style` — currently `k_and_r`.
- `max_line_length`, `goal_line_length` — integers, both ≥ 40.
- `line_ending` — `auto`, `lf`, `crlf`, or `cr`.
- `blank_lines_between_procs`, `blank_lines_between_blocks`,
  `max_consecutive_blank_lines` — integers.
- `ensure_final_newline`, `trim_trailing_whitespace`,
  `space_after_comment_hash`, `space_between_braces`,
  `enforce_braced_variables`, `enforce_braced_expr`,
  `expand_single_line_bodies`, `replace_semicolons_with_newlines`,
  `align_comments_to_code`, `expand_abbreviations` — booleans.
- `min_body_commands_for_expansion` — integer.
- `boolean_form` — `true/false`, `yes/no`, `on/off`, `0/1`, or `preserve`.
- `alignment` — `collapse`, `preserve`, or `align`.
- `alignment_min_rows`, `alignment_majority`, `alignment_max_gap`,
  `alignment_max_widen`, `alignment_number_rows` — integers.
- `alignment_numbers` — `auto`, `left`, `right`, or `decimal`.
- `alignment_headings`, `alignment_comments`, `alignment_continuations` —
  booleans.
- `docstring_style`, `docstring_tag_style`, `docstring_decoration`,
  `docstring_decoration_char`, `docstring_decoration_width` — the look of a
  generated docstring.

Every key is also an editor setting (`tclLsp.formatting.*`, in camelCase), and
a file can set it for itself in a
[formatting comment](features/kcs-feature-formatting.md).
Defaults and ranges are in the
[configuration contract](../design/contracts/xdg-config.md).

### `[style]`

Style settings that affect linting but not formatting.

- `line_length` — integer, ≥ 40. The
  [W111](codes/kcs-diagnostic-w111-line-too-long.md) threshold.
- `nonAscii` — `default`, `strict`, `confusables`, `common`, or `off`. How
  much non-ASCII text
  [W108](codes/kcs-diagnostic-w108-non-ascii-characters.md) flags. `default`
  is `strict` for iRules and iApps and `confusables` otherwise.

### `[workspaceScan]`

Bounds the on-disk scan that seeds the cross-file index at start-up.

- `max_files` — integer, ≥ 1, default `2000`. How many Tcl files the
  server reads from disk across **all** workspace folders together.
- `persist_index` — boolean, default `false`. Reuse disk-backed index facts
  across native server restarts. The editor key is
  `tclLsp.workspaceScan.persistIndex`.
  [Workspace index settings](kcs-howto-reuse-the-workspace-index.md)

Files past the budget are never read, so they are missing from
workspace symbols, cross-file go-to-definition, `package require`
resolution and the cross-file half of W120/W123 — raise it if your
project has more Tcl files than the budget, lower it if start-up is
slow on a big tree or a network drive. Files you open in the editor are
always analysed, whatever this says.

```ini
[workspaceScan]
max_files = 6000
```

The setting applies to the whole session — one scan serves every folder
— so it is read from the primary workspace root's merged configuration;
a per-folder `.tcl-lsp.ini` value for a *secondary* root has no effect.
Editors set the same thing as `tclLsp.workspaceScan.maxFiles`, and
changing it re-runs the scan without a restart.

### `[workspaceScan.cacheLimits]`

Set session budgets for queued index rows and retained build, library, and
compiled artifact databases. The equivalent editor setting is
`tclLsp.workspaceScan.cacheLimits`. [Limit names and defaults](kcs-howto-reuse-the-workspace-index.md#set-cache-limits)

### `[notifications]`

Which one-time messages the server may show.

- `environment_kind` — boolean, default `true`. The message that
  explains a tool environment such as Vivado or Quartus as a Tcl release
  plus library packages. Set it to `false` to hide it in an editor with
  no settings screen.

```ini
[notifications]
environment_kind = false
```

Editors set the same thing as `tclLsp.notifications.environmentKind`, and
an editor that sends it wins over the global `config.ini`. See
[Tool Environments](features/kcs-feature-tool-environments.md).

### `[packages]` and `[packages.provides]`

How the modelled interpreter loads packages.

- `preferLatest` — boolean. Start the interpreter with `package prefer
  latest` already in force, as `TCL_PKG_PREFER_LATEST` in the environment
  (or, on Tcl 9.0+, an unstable build of Tcl) does. Decides which release
  a `package require` navigates into when a prerelease and a stable
  version both satisfy it.

`[packages.provides]` says what loading one package also loads. Every
key is a **package name**, so there is no fixed key list:

```ini
[packages.provides]
myExtension = Tk
bigWrapper = Tk, Img
```

Use it for a **compiled** extension — a `.dll` / `.so` whose C `Init`
calls `Tcl_PkgRequire` or `Tk_InitStubs`. A Tcl wrapper package is found
on its own, because the server reads the `package require`s in the files
its `pkgIndex.tcl` loads; a binary one has no Tcl text to read, so the
link has to be declared. Declarations chain, so `a = b` plus `b = Tk`
means requiring `a` gets you Tk. The per-file equivalent is a
`# tcl-lsp: package myExtension provides Tk` comment, which is also the
only form the `tcl` CLI reads. See
[how do I tell tcl-lsp that a binary extension also loads Tk?](kcs-howto-declare-a-package-a-binary-extension-loads.md).

### `[iruleslx.plugins]` and `[iruleslx.rules]`

iRulesLX only. They tell the server which directory holds a plugin's
sources, so `ILX::call`/`ILX::notify` can navigate to the
`ILXServer.addMethod` that implements the method.

Every key is a **plugin name** — the `PLUGIN` word of
`ILX::init PLUGIN EXTENSION` — so there is no fixed key list:

```ini
[iruleslx.plugins]
prod_plugin = workspaces/ws_alpha

[iruleslx.rules]
prod_plugin =
    irules/http
    irules/tcp
```

- `[iruleslx.plugins]` — `PLUGIN = <workspace directory>`. Needed only
  when the plugin's name differs from the directory that holds its
  `extensions/`; when the two match, navigation already works with no
  configuration. A declared plugin ignores the directory-name rule
  entirely, so this can also correct a directory that happens to
  collide with a plugin name.
- `[iruleslx.rules]` — `PLUGIN = <directory>[, <directory>…]`, one per
  line or comma-separated. Extra directories to search for iRules that
  call this plugin, on top of the workspace's own `rules/`. Use it when
  your repository keeps its iRules outside the workspace it builds.
  These directories *are* searched recursively (to 8 levels); `rules/`
  itself is not. An entry for a plugin with no `[iruleslx.plugins]`
  entry is ignored.

Paths are relative to the folder the config file is in; absolute paths
are taken as given. In the global `config.ini` prefer absolute paths —
a relative one resolves against whichever workspace folder is reading
it. The same settings are available to editors as `tclLsp.iruleslx`
(`{ "plugins": {…}, "rules": {…} }`).

### What you cannot put in an INI file

A handful of settings are only honoured when they come from editor
settings via `workspace/configuration`; the INI parser ignores them:
the `runtimeValidation`, `testing`, `ai`, `packageManager`, `notifications`, and
`web` sections.

If you set one of these in `config.ini` or `.tcl-lsp.ini` it has no
effect — use your editor's settings instead. See
[kcs-qa-how-tcl-lsp-loads-configuration.md](kcs-qa-how-tcl-lsp-loads-configuration.md)
for the full list of layers and where to put each kind of setting.

## Related

- [KCS index](README.md)
- [How does tcl-lsp load configuration, and what overrides what?](kcs-qa-how-tcl-lsp-loads-configuration.md)
- [How do I turn a diagnostic, optimisation, or shimmer off?](kcs-howto-suppress-diagnostics.md)
- [How do I turn off all diagnostics for certain files?](kcs-howto-exclude-files-from-diagnostics.md)
- [Per-code catalogue](codes/README.md)
- [iRulesLX remote methods](../design/f5/iruleslx-remote-methods.md)
- [Glossary](../GLOSSARY.md)
