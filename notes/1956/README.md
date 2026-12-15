# #1956 Tcllib Clay class navigation

The exploratory replay used fresh frame-alias candidate `5c922a178` products and the Tcllib 2.0 corpus `modules/httpd/httpd.tcl` and `modules/virtchannel_base/cat.tcl`. In each file, open a fresh LSP session under `tcl8.6`, settle diagnostics and request `textDocument/documentSymbol`, definition and references with `includeDeclaration: true`.

`httpd.tcl` returns no class symbols and no definition or references at the `connect` declaration on line 773 or the two `my connect` callback heads on lines 1011 and 1014. The `cat.tcl` control lists `implementation` and returns one definition and three references at each `Post` occurrence on lines 72, 126 and 127. Line numbers here are one-based. [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1956#issuecomment-7719816404)

For the Tcl control, append Tcllib's `modules` directory to `auto_path`, source the two files and check `info commands ::tcl::chan::cat::implementation` and `info class definition ::tcl::chan::cat::implementation Post`, then the corresponding queries for `::httpd::server` and `connect`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each expose both classes and methods. Tcl 8.4 rejects the multi-version `package require` form. The pinned Tcl 8.5 build lacks the external TclOO package required by `cat.tcl` and falls below the declared Tcl release in `httpd.tcl`.

The original [Clay definer issue](https://github.com/bitwisecook/tcl-lsp/issues/1956) covers class discovery and method navigation. [#1655](https://github.com/bitwisecook/tcl-lsp/issues/1655) tracks the separate `::clay::dialect::create` factory-prefix proof. Dedicated issue-worktree verification follows.

The [small Clay control](repros/clay-method-prefix.tcl) creates a class with `clay::define`, calls `connect` through a `namespace code` prefix, then replaces the method on the existing class with another `clay::define`. From this directory run `TCLLIB_2_0_DIR=/path/to/tcllib-2.0 tclsh8.6 repros/clay-method-prefix.tcl`. Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0 each print `::FactoryCase::Widget {first sample}` and then `::FactoryCase::Widget {second sample}` and exit 0 with empty stderr. The Tcl 8.4 package scan rejects the multi-argument `package vsatisfies` call in Tcllib's package index, and the Tcl 8.5 reference cannot find a compatible Clay package.

The dedicated `codex/audit-1956-clay-definer` worktree starts from `rust` `4aea90ba6`. The new regressions check the class and method symbols from `clay::define` and both `socket -server` callback heads from `::clay::define`. The fresh baseline will replay both corpus files with `--require-fresh` under Tcl 8.6 and 9.0, then run `cargo test --locked -p tcl-lsp-server --test e2e clay_define_ -- --nocapture`.

The Clay navigation worktree fast-forwarded to `rust` `f95c03d89` with both editor tests unchanged. A third regression uses the pinned Tcllib `httpd.tcl` directly. It checks `::httpd::mime`, `::httpd::reply`, and `::httpd::server` in the class map and the reference locations of the declaration and both `socket -server` prefixes. Run it with `TCLLIB_2_0_DIR=/path/to/tcllib-2.0 cargo test --locked -p tcl-lsp-core --lib clay_define_connect_resolves_both_httpd_callback_references -- --nocapture`. The baseline waits for the shared build directory.

The fresh baseline at `f95c03d89` started while the Tk PR entered review. It builds the CLI and language server, replays both full Tcllib files and the pinned Tcl references, then runs both editor regressions and the `httpd.tcl` reference regression.

Fresh `f95c03d89` products reproduce all three missing `connect` navigation sites in `httpd.tcl` on the Tcl 8.6 and 9.0 profiles. The three `Post` sites in `cat.tcl` each resolve to the declaration and all three references. The CLI and settled LSP output differ only by one W120 per file, which the server refines through its package resolver. The two editor regressions each fail at the expected class-symbol or callback-definition assertion.

The `httpd.tcl` core regression also failed at the missing `::httpd::mime` class. Commit `787190a1588d3aee11e11f180fc607e6a1b3bd33` records all three fail-first tests.

Candidate `26c51a4bd` supplies the Clay package identity, TclOO member grammar and create-or-extend form in the registry. Tcl 8.6–9.1 agree that a name alone can create a class, that inline member definitions require an existing class, and that a later inline member definition can replace the method. The fresh candidate replay is queued behind the Tk checks.
