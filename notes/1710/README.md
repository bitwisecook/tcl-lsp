# #1710 static Tk model and geometry controls

An exploratory comparison used the CLI and LSP products from the frame-alias build `5c922a178`. The repository's VS Code `tk-preview.tcl` fixture returns schema 1, the requested URI and document version, and four widgets. CLI and settled LSP diagnostics are clear.

Open the [geometry fixture](repros/geometry.tcl) with the Tk profile and request `tcl-lsp.tkPreview` through `workspace/executeCommand` with the URI and version of the open document. The model records one geometry conflict, one orphan, and two uncertainties. The CLI and settled LSP agree on TK1001 at CLI 9:6 and TK1002 at CLI 6:1. Remove `grid .main.gridded` for the `pack` and `place` control. It retains the orphan diagnostic and records zero geometry conflicts. Run `tcl_probe.py diag --dialect tk --require-fresh --show-suppressed` with the fixture and the build's CLI to repeat the CLI side.

The source already routes LSP and MCP through the shared `TkUiModel` implementation. The VS Code command checks the model schema, URI and document version. The JetBrains action uses the same schema and URI with the document hash. These controls exercise the server and CLI. The upstream Tk release inventory, the editor and MCP integration runs, and the remaining measurement work are still queued. [Parent issue](https://github.com/bitwisecook/tcl-lsp/issues/1710)
