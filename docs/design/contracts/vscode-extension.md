# VS Code extension contracts (client-side integration)

What the VS Code extension owns as the primary client integration surface for
LSP capabilities and user-visible workflows. Read it when diagnostics,
commands, or semantic tokens regress in the editor even though the server's
own tests pass.

## Decision rules / contracts

1. The extension renders what the server advertises; it never assumes a
   capability or a command the server did not declare at `initialize`.
2. A client-side filter or renderer never drops a diagnostic the server
   published — masking one here hides a server bug.
3. An extension change goes through `make lint-ts`, `make typecheck-ts`, and
   `make test-ext` (plus `npm run test:web` in `editors/vscode` when it
   touches the browser host).
4. Settings and command contributions in `package.json` are **generated**
   (`cargo xtask gen-vscode-package` / `gen-editor-settings` /
   `gen-editor-catalogs`) from the server-side declarations, so a new setting
   is one edit on the Rust side, not two that can drift.
5. Every `package.json` default is the server's own default. VS Code echoes
   each default as though the user chose it, and the server never guesses
   which it was ([config-precedence.md](config-precedence.md)), so a default
   that differs changes behaviour in VS Code alone. The generated sections
   read theirs off the declaration: the formatter section off
   `FormatterConfig::default()`, `tclLsp.style.nonAscii` off `NonAsciiMode`
   (its `default` choice is the per-dialect one), `tclLsp.style.lineLength`
   off `source_style::DEFAULT_LINE_LENGTH`. The hand-written sections
   (`General`, `Features`, `Runtime Validation`, `AI`, …) stay hand-written
   because most of their keys are client-only and the feature toggles are
   tri-state: a `null` toggle resolves through `clientCore.ts` to an
   inherited editor setting whose VS Code default agrees with the server, or
   else to `src/generated/featureDefaults.ts`, generated from
   `tcl_lsp_core::feature_toggles`. An inherited setting is read under each
   Tcl language id, so a `[tcl]` override counts, and the toggle is on while
   any Tcl language has the setting on: the server's toggle covers them all,
   and VS Code applies the setting in each editor itself.
   `tclLsp.features.linkedEditingRange`
   inherits nothing: VS Code gates the request on `editor.linkedEditing`
   itself, per editor and with language overrides, and Start Linked Editing
   asks regardless of it.

## File-path anchors

- `editors/vscode/src/extension.ts` — desktop activation;
  `extensionBrowser.ts` + `webLspTransport.ts` — the browser host.
- `editors/vscode/package.json` — contributions (generated sections).
- `editors/vscode/src/generated/` — the xtask-generated catalogues.
- `editors/vscode/src/test/` — desktop suites; `src/test/web/` — browser.

## Failure modes

- Command registrations drifting from server feature set.
- A `package.json` default, or the value a `null` feature toggle resolves to,
  that differs from the server's: the same file then formats or lints
  differently in VS Code than under the `tcl` CLI or another editor.
- Client filtering/rendering masking server diagnostics.
- Packaging/build changes breaking activation paths.

## Test anchors

- `editors/vscode/src/test/` — the extension test suite, run against the
  packaged extension.
- `rust/tcl-lsp-server/tests/e2e/` — the server-side behaviour the extension
  renders.
- `rust/tcl-lsp-server/src/editor_default_parity.rs` — applies every
  `package.json` default and asserts `getEffectiveConfig` does not move; the
  `configSettings` suite asserts each `null` feature toggle resolves to the
  server's default (rule 5).
- `.github/workflows/ci.yml` (`test-ext` for the desktop host, `test-ext-web`
  for the browser host).

## Discoverability

- [Design doc index](../README.md)
- [LSP diagnostics publication model](lsp-diagnostics-publication.md)
- [LSP feature providers](lsp-feature-providers.md)
- [release and publish](release-and-publish.md)
