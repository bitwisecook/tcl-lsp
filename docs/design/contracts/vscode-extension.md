# VS Code extension contracts (client-side integration)

What the VS Code extension owns as the primary client integration surface for
LSP capabilities and user-visible workflows. Read it when diagnostics,
commands, or semantic tokens regress in the editor even though the server's
own tests pass.

## Decision rules / contracts

1. The extension renders what the server advertises; it never assumes a
   capability or a command the server did not declare at `initialize`.
2. The client renders published diagnostics for workspace documents by
   default. The explicit diff and review display settings described below
   control where those diagnostics appear.
3. An extension change goes through `make lint-ts`, `make typecheck-ts`, and
   `make test-ext` (plus `npm run test:web` in `editors/vscode` when it
   touches the browser host).
4. Server settings and generated command contributions in `package.json`
   come from the server-side declarations (`cargo xtask gen-vscode-package`,
   `gen-editor-settings`, and `gen-editor-catalogs`). The manifest owns
   VS Code display settings such as `tclLsp.viewOnlySchemes`.

## Diff and review documents

`clientCore.ts` adds the configured review schemes to the desktop document
selector at startup. The browser selector already accepts any scheme. Shared
middleware clears diagnostics for review schemes and filters foreign review
URIs from navigation and rename results. Requests from inside a revision can
still return locations in that revision. `showReferences.ts` applies the same
filter to code lens results, which bypass the middleware.

The server still analyses open revisions to supply semantic tokens and hover.
They can affect server-side cross-file analysis and code lens reference counts.
`tclLsp.suppressDiagnosticsInDiffEditors` separately controls diagnostics for
working files displayed only in a diff editor.

## File-path anchors

- `editors/vscode/src/extension.ts` — desktop activation;
  `extensionBrowser.ts` + `webLspTransport.ts` — the browser host.
- `editors/vscode/package.json` — contributions (generated sections).
- `editors/vscode/src/generated/` — the xtask-generated catalogues.
- `editors/vscode/src/test/` — desktop suites; `src/test/web/` — browser.

## Failure modes

- Command registrations drifting from server feature set.
- Client filtering/rendering masking server diagnostics.
- Packaging/build changes breaking activation paths.

## Test anchors

- `editors/vscode/src/test/` — the extension test suite, run against the
  packaged extension.
- `rust/tcl-lsp-server/tests/e2e/` — the server-side behaviour the extension
  renders.
- `.github/workflows/ci.yml` (`test-ext` for the desktop host, `test-ext-web`
  for the browser host).

## Discoverability

- [Design doc index](../README.md)
- [Highlight Tcl in Git and review views](../../kcs/kcs-howto-highlight-tcl-in-git-and-review-views.md)
- [LSP diagnostics publication model](lsp-diagnostics-publication.md)
- [LSP feature providers](lsp-feature-providers.md)
- [release and publish](release-and-publish.md)

## Packaged Tcl highlighting control

For the [plain Tcl report](https://github.com/bitwisecook/tcl-lsp/issues/34),
open a `.tcl` file containing a procedure with commands, substitutions and
literal data in the packaged VS Code extension. Check the Tcl language ID,
server attachment and semantic tokens for nested commands and variables.
Exercise that same fixture with semantic highlighting disabled to verify the
lexical grammar fallback. Existing BIG-IP and iRules fixtures cover their
own language modes. Keep the report's exact editor context as pending when
it cannot be recovered.
