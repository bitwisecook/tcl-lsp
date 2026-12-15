# #1956 Tcllib Clay class navigation

The exploratory replay used fresh frame-alias candidate `5c922a178` products and the Tcllib 2.0 corpus `modules/httpd/httpd.tcl` and `modules/virtchannel_base/cat.tcl`. In each file, open a fresh LSP session under `tcl8.6`, settle diagnostics and request `textDocument/documentSymbol`, definition and references with `includeDeclaration: true`.

`httpd.tcl` returns no class symbols and no definition or references at the `connect` declaration on line 773 or the two `my connect` callback heads on lines 1011 and 1014. The `cat.tcl` control lists `implementation` and returns one definition and three references at each `Post` occurrence on lines 72, 126 and 127. Line numbers here are one-based. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1956#issuecomment-7719816404)

For the Tcl control, append Tcllib's `modules` directory to `auto_path`, source the two files and check `info commands ::tcl::chan::cat::implementation` and `info class definition ::tcl::chan::cat::implementation Post`, then the corresponding queries for `::httpd::server` and `connect`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each expose both classes and methods. Tcl 8.4 rejects the multi-version `package require` form. The pinned Tcl 8.5 build lacks the external TclOO package required by `cat.tcl` and falls below the declared Tcl release in `httpd.tcl`.

The original [Clay definer issue](https://github.com/bitwisecook/tcl-lsp/issues/1956) covers class discovery and method navigation. [#1655](https://github.com/bitwisecook/tcl-lsp/issues/1655) tracks the separate `::clay::dialect::create` factory-prefix proof. Dedicated issue-worktree verification follows.
