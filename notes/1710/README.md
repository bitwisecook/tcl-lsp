# #1710 static Tk model and geometry controls

An exploratory comparison used the CLI and LSP products from the frame-alias build `5c922a178`. The repository's VS Code `tk-preview.tcl` fixture returns schema 1, the requested URI and document version, and four widgets. CLI and settled LSP diagnostics are clear.

Open the [geometry fixture](repros/geometry.tcl) with the Tk profile and request `tcl-lsp.tkPreview` through `workspace/executeCommand` with the URI and version of the open document. The model records one geometry conflict, one orphan, and two uncertainties. The CLI and settled LSP agree on TK1001 at CLI 9:6 and TK1002 at CLI 6:1. Remove `grid .main.gridded` for the `pack` and `place` control. It retains the orphan diagnostic and records zero geometry conflicts. Run `tcl_probe.py diag --dialect tk --require-fresh --show-suppressed` with the fixture and the build's CLI to repeat the CLI side.

The source already routes LSP and MCP through the shared `TkUiModel` implementation. The VS Code command checks the model schema, URI and document version. The JetBrains action uses the same schema and URI with the document hash. These controls exercise the server and CLI. The upstream Tk release inventory, the editor and MCP integration runs, and the remaining measurement work are still queued. [Parent issue](https://github.com/bitwisecook/tcl-lsp/issues/1710)

## Tk 9.1 attribute table methods

Open [attribute-table.tcl](repros/attribute-table.tcl) under the Tcl 9.1 profile and wait for diagnostics to settle. On fresh `cf778f6b9` products, `textDocument/hover` at 2:13 returns no hover, and `textDocument/completion` at 3:11 returns no items. The toggle-switch control in the same document provides hover at 5:11 and offers `state` at 6:11. Positions are zero-based UTF-16. Tk 9.1.0 creates a command under the literal table name in the caller's namespace and exposes `set`, `get`, `unset`, `clear`, `exists`, `names` and `pathnames`. The descriptor currently has only the creating subcommand. [Upstream C implementation](https://github.com/tcltk/tk/blob/core-9-1-0/generic/tkCmds.c#L731) [Issue update](https://github.com/bitwisecook/tcl-lsp/issues/1710#issuecomment-7727798542)

For the diagnostic controls, run `tcl_probe.py diag --dialect tcl9.1 --require-fresh --show-suppressed` on the version declaration and `tk attribtable attrs` followed by `attrs set . sample text` and `attrs exists . sample`. CLI and settled LSP both produce no findings. Removing `attrs` from the declaration yields E002 at CLI 2:1 and LSP 1:0. The toggle-switch control is also clear. The pinned Tk 8.4.20, 8.5.19, 8.6.18 and 9.0.4 sources lack `tk attribtable`. The commands in the editor fixture are analysed as text.

`AttribTableProc` confirms the catalogue rows for a table command. Counts exclude the method and table name. [Tk 9.1.0 source](https://github.com/tcltk/tk/blob/core-9-1-0/generic/tkCmds.c#L782)

| Method | Arguments |
| --- | --- |
| `set` | `pathName name value ?name value ...?` |
| `get` | `pathName ?name ?defaultValue??` |
| `unset` | `pathName name ?name ...?` |
| `clear` | `pathName` |
| `exists` | `pathName ?name?` |
| `names` | `pathName` |
| `pathnames` | zero arguments |

The registry models a named factory through `CommandSpec::creates_instance_at` and `CommandSpec::object_class`. `SubCommand::defines_command_at` records a callable name. Tk binds a named instance through a subcommand, so registering the seven method rows needs the instance class at that subcommand position.

The dedicated `codex/audit-1710-tk-instance` worktree starts from `rust` `599108928`. The two regressions in `rust/tcl-lsp-server/tests/e2e/tcl91.rs` check the hover at `attrs pathnames`, completion after `attrs pathn`, all seven method labels, and the existing toggle-switch hover and completion. The queued fresh baseline builds the CLI and LSP server, replays the geometry and attribute-table controls, then runs `cargo test --locked -p tcl-lsp-server --test e2e tk_attribute_table_ -- --nocapture`. The pinned Tk 9.1.0 test and manual also enumerate the method set and exact argument shapes. [Upstream tests](https://github.com/tcltk/tk/blob/core-9-1-0/tests/attribtable.test) [Upstream manual](https://github.com/tcltk/tk/blob/core-9-1-0/doc/attribtable.n)

The dedicated worktree fast-forwarded to `rust` `7a085a92c`. The two regression changes are unchanged and remain queued for their fresh baseline.

The dedicated Tk worktree fast-forwarded to `rust` `4aea90ba6`. The two regression changes have the same patch identity and remain queued.

The dedicated fresh `4aea90ba6` baseline is building while the numeric-reader PR is in CI. It runs the CLI and settled LSP geometry and method fixtures before the two fail-first tests.

Fresh `4aea90ba6` CLI and LSP builds pass the three preview controls. The method-replay harness now passes zero-based coordinates to `tcl_probe` using its `line0` and `col0` keys. `attrs pathnames` still has no hover, and completion after `attrs pathn` is empty. The complete method position falls back to 2,306 general labels. The toggle-switch control hovers and offers `state`. CLI and settled LSP agree on every method and diagnostic fixture. The valid attribute calls have no findings, and `tk attribtable` without its name has E002 at CLI 2:1 and LSP 1:0. The two e2e regressions are running.

`cargo test --locked -p tcl-lsp-server --test e2e tk_attribute_table_ -- --nocapture` failed in exactly two tests on the dedicated baseline. The hover was empty and completion returned no items. The existing toggle-switch checks passed before those assertions. The two red tests are committed at `ab8c0c309`. Tk 9.1 returns the newly registered command name with its namespace. The added namespace control checks both the local and qualified spellings against an unrelated global procedure with the same tail. It is running against the baseline.


The namespace control failed with empty hover for the local attribute table on the dedicated baseline and is committed at `5e2acfe9a`. The positive assertions cover the local and fully qualified table names. The unrelated global procedure keeps its ordinary hover. Candidate `2c1835909` records the qualified binding during the existing analysis walk, preserves it through the per-item graft, and takes the factory and methods from the registry. The replay builds fresh CLI and LSP binaries, reruns the preview and method fixtures, and checks the three editor regressions, the Tk release profile and the SpecTcl round trip.

Fresh `2c1835909` products pass all three preview fixtures, all three method and diagnostic fixtures, and the three focused editor regressions. The local and fully qualified `attrs pathnames` calls both hover in the namespace control and the unrelated global proc supplies no method hover. Tcl 8.4, 8.5, 8.6 and 9.0 profiles have no table-method hover and report W135 at CLI 2:4 and LSP 1:3. CLI and settled LSP agree in each case.

A headless Tcl 9.1.0 probe runs Tk 9.1.0's original `TkMakeEnsemble`, `AttribtableCmd` and `AttribTableProc`, with window operations disabled in the harness. `tk attrib attrs` inside `::app` returns `::app::attrs`, `attrs pathn` and `::app::attrs pathnames` return empty lists, and the unrelated global `attrs` proc returns `outside`. The original Tk code reports the exact missing-name error and all seven method names for an unknown method. The earlier pinned Tk sources lack the creating subcommand.

The same candidate showed an attribute-table hover after a user `proc tk {args} { return swallowed }` had shadowed the factory. Each of the eight pinned Tcl 8.4–9.1 shells returns `swallowed` from that procedure and reports `invalid command name "attrs"` at `attrs pathnames`. The additional regression checks that this call produces neither the hover nor a method completion. The existing document command realm carries the binding to use here.

`cargo test --locked -p tcl-lsp-server --test e2e tk_attribute_table_factory_respects_a_shadowing_command -- --nocapture` exited 101 against `2c1835909`. It reached the hover assertion and returned the attribute-table `pathnames` documentation. Commit `3534357b2` records the failing test. Commit `dcba59351` uses the document's resolved command identity before binding a named subcommand factory. Hover and completion share the namespace-qualified receiver lookup, and hover uses the recorded bindings without adding a constructor parse.

Fresh `dcba59351` CLI and settled LSP products replayed the three preview cases, the three method and diagnostic cases and the six namespace, older-release and shadowing cases. The original positive and older-release controls all match. The shadowed table method returns no hover. The focused editor suite runs with `cargo test --locked -p tcl-lsp-server --test e2e tk_attribute_table_ -- --nocapture`.

For the preview snapshot controls, open `editors/vscode/testFixture/tk-preview.tcl` under the Tk profile and request `tcl-lsp.tkPreview` through `workspace/executeCommand`. The VS Code request passes `uri` and `version: 1`. The JetBrains request passes `uri` and `document_sha256`, the SHA-256 of the editor text. Fresh `dcba59351` products return schema 1, the same four widgets and the same model for both. Version 2 and a differing digest return `ContentModified` for the open snapshot. An argument containing detached source alone returns no model.

The fresh `dcba59351` build still hovers the registry method when the procedure is declared as `proc ::tk` or as `proc ::app::tk` from outside `::app`. Declaring the same local procedure directly in the `namespace eval ::app` body suppresses the hover. All eight Tcl pins execute the qualified procedures and report `invalid command name "attrs"` afterwards. The qualified regression covers both declarations while the exact cases are still red.

The test `tk_attribute_table_factory_respects_qualified_procedure_declarations` exited 101 on both expected hover results and is committed at `37e23a082`. Candidate `ce6136da9` shares the compiler's existing live qualified procedure lookup with the named factory recogniser. Fresh products pass three preview cases, three method and diagnostic cases, and nine namespace, release and shadowing cases. All CLI and settled LSP diagnostic pairs agree. The positive control inside `::app` invokes the local `tk` procedure and the explicit global `::tk` factory, with hover only on the resulting table. The headless Tk 9.1.0 reference returns `swallowed` for the procedure, `::app::attrs` for the factory, `invalid command name "absent"` for the name the procedure did not create, and an empty path list for `attrs`.

The editor version and hash requests also agree on `ce6136da9`, and stale snapshots and detached source are rejected. The five focused Rust regressions are running. The full touched suites cover `tcl-compiler`, `tcl-lsp-core`, `tcl-lsp-server`, `tcl-registry`, `tcl-spectcl` and `tcl-spec-studio` before `make rust-check` and `make prep-pr`.

On `ce6136da9`, all five focused LSP regressions passed, as did `cargo test --locked -p tcl-registry --lib tk_subcommands_follow_the_official_release_profiles` and `cargo test --locked -p tcl-spec-studio --test spectcl_roundtrip every_command_in_every_dialect_round_trips_through_spectcl`. The six touched crate suites are running.

The full touched-crate run passed 10,712 compiler tests, 3,748 LSP core tests, 2,557 language-server tests, and 1,488 registry tests, with 11 existing ignores. The single failure after 279 passing Studio tests was `fields_doc_matches_the_schema`. Cargo stopped before reaching the full `tcl-spectcl` suite and the doctests. Regenerating `docs/references/command-spec/fields.md` through `UPDATE_REFERENCE=1` on the compiled reference test updates only the field's applicability and description. The unchanged check then passes without the update flag. Commit `ced625ddc` contains only that generated Markdown change. The complete Studio and SpecTcl suites and the four other crates' doctests are running after an idle shared-target cleanup, before both repository gates.

The complete Studio suite passed 344 tests on `ced625ddc`. SpecTcl then stopped at the checked-in pack digests after 351 passing tests. Its exhaustive command rendering now includes the default `SubCommand::creates_instance_at: None` field. `cargo xtask pack-goldens` rewrote eight snapshots. A comparison of all 25 shipped packs and 1,516 commands reproduced the previous snapshots when removing only that field from the command renderings. The comparison accounts for all 35 digest changes, which are committed at `630148af3`. The Studio and SpecTcl suites and the other four crates' doctests run again before the two pre-PR gates.

After the snapshot refresh, `cargo test --locked -p tcl-spec-studio -p tcl-spectcl` passed 344 Studio and 493 SpecTcl tests, with one existing ignore. The remaining four crates' doctests passed 11 tests with one existing ignore. The source files are identical to the head that passed the other 18,505 crate tests. The total is 19,353 passing tests and doctests and 13 existing ignores. `make rust-check` is now running on `630148af3`.

The first `make rust-check` on `630148af3` found that `subcommand_rest` had 103 lines against Clippy's limit of 100. Commit `4e6912dcd` moves the identical factory-field insertion to `subcommand_identity`, which already drafts the other subcommand argument positions. A source comparison confirms that the rest of the file is byte-identical. The full Studio suite and both gates are running on the new head.

The Studio suite passed again on `4e6912dcd`. `make rust-check` passed on that head, including fmt, Clippy, command and callback coverage, and the generated reference checks. `make prep-pr` is running.

`make prep-pr` passed on `4e6912dcdb4a32cf1080a53cb534217474196e62` with all 30 smoke checks and a clean worktree after code generation. [PR #3038](https://github.com/bitwisecook/tcl-lsp/pull/3038) is open against `rust` `f95c03d89` for review and CI. The change covers attribute-table method navigation, and the wider Tk release inventory, integration checks and analysis measurements remain with #1710.

The first review found that a later procedure hid an earlier table method. On the fresh reviewed build, [the lifetime fixture](repros/attribute-table-lifetime.tcl) has no diagnostics in the CLI or settled LSP, but `attrs pathnames` has neither hover nor method completion at either call. Replacing both call heads with `::attrs` incorrectly offers table methods at both. For Tcl 9.1, query hover at zero-based lines 2 and 4, column 10 for `attrs` or 12 for `::attrs`. Query completion one column earlier. The Tk 9.1.0 reference returns an empty path list before the declaration and `user` from the procedure afterwards for both spellings. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/3038#discussion_r4933962024)

`cargo test --locked -p tcl-lsp-server --test e2e procedure_replaces_table -- --nocapture` failed for both expected hover results on the reviewed code. Commit `ee775b19f` records the two regressions. Candidate `9655eed36` queries the analyser's existing declaration-order rule before resolving the named instance, including the fully qualified fallback. Its fresh replay, touched crate suites and both local gates are running.
