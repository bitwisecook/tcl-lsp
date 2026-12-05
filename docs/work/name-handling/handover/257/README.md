# Item 257: the `tcl-diagnostics` crate

**[completed]** 5 December 2026. Started 5 December 2026 from `b22f650b07` (`origin/work`, item 283 completed). The design is [step 12 of the compiler split](../../../../design/compiler/crate-split/12-diagnostics-optimiser.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Item 639 (the TclOO root-class check) is folded in. Item 284 (`tcl-optimiser`) ran at the same time in another session; item 285 moves the iRules checks onto the rule interfaces defined here. Related handovers: [256](../256/README.md), [283](../283/README.md), [255](../255/README.md).

Done when (plan): `rust/tcl-diagnostics` builds. After an analyser edit, the failset logs show only `tcl-diagnostics` and the crates above it rebuilt, against today's 9 crates and 2–6 minutes, and the step's measurement record (item 90) is filled.

## As built

Commits `1409b452f4` (the unit stops reading the analyser), `ae5ab93651` (the move and the consumer rewrite), `b7e093a392` (gates, ledgers, item 639), `cccc15f935` (rule hooks and their tests), `75aba736c6` (gate owners and manifests) and the close-out commit (`git log --grep "257"`), with merges of `origin/work` between them.

- **What moved into `rust/tcl-diagnostics`** (264 files, about 111k lines, as they were apart from paths): `analyser` (with `AnalysisResult`, its report capture and its `BodyReport` implementation), `compiler_checks`, `auto_path_eval`, `dead_stores`, `issued`, `regex_source`, `script_arg`, `source_command_observation`, `table_value_provenance` (crate-private) and the `test_oo_grammar` test helper. `analyser/irules_event_checks.rs` moved with the analyser for now; item 285 moves it to `tcl-irules`. `irules_checks` stays in `tcl-compiler` for item 285.
- **Moved down first** (`1409b452f4`), so nothing left in `tcl-compiler` names the analyser:
  - the stub grammar and the declared-surface scan (`analyser/types/stubs.rs`, `analyser/utils/stub_directives.rs`, `matches_marker`) are `tcl_binding::stubs`;
  - `source_graph` and `object_types` read the report through `tcl_binding::command_binding::BodyReport` (one new method, `original_vendor_procedure_declarations`) instead of `AnalysisResult`, so both stay whole in `tcl-compiler`;
  - the analyser's three unit queries are `FunctionUnit` methods: `original_definition_places`, `special_variable_definition` and `writes_externally_read_special_variable`;
  - the report-body correspondence is `tcl_compiler::report_correspondence`;
  - `HostEventContext` is `tcl_model::host_event`.
- **The crate sits above `tcl-compiler`.** The analyser builds and reads compilation units, and `compilation_unit` goes to `tcl-unit` with item 258. So `tcl-diagnostics` depends on `tcl-compiler` as a stand-in for `tcl-unit` (layer 4a, rank 9; `tcl-compiler` stays rank 8), and swaps that edge when item 258 builds it.
- **Dependencies:** `tcl-compiler`, `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-source`, `tcl-names`, `tcl-values`, `tcl-model`, `tcl-expr`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-cmd-core`, `tcl-regex`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `tcl-ir`, plus `rustc-hash`, `regex` and `unicode-general-category` (which `tcl-compiler` no longer needs). No features, no dev-dependencies, no edge to `tcl-catalogue` and none to `tcl-optimiser`.
- **The rule interfaces** (`tcl_diagnostics::rules`): `UnitRule` (a check over a built unit), `SiteRule` (a check at each command site of the analyser's walk, given a `SiteContext` with the command, its words and tokens, the enclosing host event and the registry view), `RuleSet` and `RuleSetId`. Rules report `tcl_model::diagnostic::Diagnostic`. An entry point registers a set with `Analyser::with_rules`; the analyser runs the site rules after its own site checks and the unit rules before its unit passes, under the walk's resolved input. Nothing registers a set yet: item 285 moves the iRules checks onto it.
- **Visibility.** 60 items in `tcl-compiler` (and 5 re-exports of them) went from `pub(crate)` or `pub(super)` to `pub` because the analyser or the compiler checks read them (listed in the commit; mostly unit, shimmer, taint, value-transfer and report-correspondence queries). The moved crate adds no `#[doc(hidden)]`; `crate-layer` checks it. No item was widened for a test.
- **Consumers** name `tcl_diagnostics::<module>` directly: 41 crates gained the edge (about 1,000 files rewritten). `retired-api-gate` rejects `tcl_compiler::` for the eight moved modules (one-line `anywhere(..)` needles; the 55 item needles they subsume are gone).
- **Ledgers and gates.** `crate-layers.tsv` (`tcl-diagnostics	4a	9	generic`) and `crate-roles.tsv`; `deny.toml` regenerated; the layering owners list the crate's allowed dependencies (with `tcl-compiler` marked as the stand-in for `tcl-unit`) and `LEGACY_PROTECTED`; the analysis and grammar source scans, `ANALYSIS_TIER_ROOTS`, the `diag-emission`, `dialect-drift` and `registry-axes` roots, and the hidden-API crate list name it. `module-layers.tsv` drops the analyser rows and adds `report_correspondence` (report: 29 modules, 4 back-edge references in 1 pair, `body_analysis_capsule` → `optimiser`, which item 284 owns). The owner-resolution manifest's 19 analyser rows name `tcl-diagnostics`; three routes into `tcl-compiler` are now public, cross-crate routes (`object_handle_facts_for_analysis`, `ModuleProcedures::original_source_module`), and the `ObjectHandleFacts::retain_report_source` route row is gone (the method is public on a public type, in a private module the checker's foreign route cannot follow; its owner row still names it). The one-oracle owners add `tcl_binding::stubs` (`DeclaredSurface`) and `tcl-diagnostics` (`command_table_transitions`); the grammar-bypass row for `matches_marker` follows it to `tcl-binding`. The walker, parser-review, split-test, test-cleanup and grammar-bypass ledgers, the name-resolution proof pages, the contract and design pages and `project-layout.md` follow the files. Eight host lockfiles were updated (`tcl-diagnostics` added; `tcl-vm-wasm` drops `unicode-general-category`). Historical records (handovers, the plan's earlier entries, test-provenance comments, validation rosters) keep the paths they were taken at.
- **Item 639.** `method_set_unknowable` recognised the TclOO root classes by trimming a leading `::` by hand. It now compares `tcl_syntax::naming::normalise_qualified_name(written)` against `::oo::object` and `::oo::class`, so `oo::object`, `::oo::object`, `::::oo::object` and `oo::::object` all name the root class (tclsh 8.6.18, 9.0.4 and 9.1.0 agree: each spelling as a superclass gives `unknown method "zz": must be destroy`). `owner-resolution` passes.

## Tests

- Inline tests moved with their files unchanged apart from paths: 279 `#[test]`s in `rust/tcl-diagnostics/src`. The 30 stub-grammar tests moved from `analyser/utils/tests.rs` to `tcl-binding/src/stubs/tests.rs`, unchanged apart from paths.
- Rewritten (1 test): `tcl-compiler-it`'s `an_unknown_abstract_input_does_not_close_the_result_store` called `Analyser::analyse_in_extensible_host_for_test`, a `test-support` helper on the moved analyser. The helper is deleted; the test builds the same analyser with the public `with_resolved_input` and `with_source_analysis_entry`. No assertion changed.
- Path-only rewrites: about 1,000 files across the `-it` crates and consumers. None changes an assertion.
- New: `retired_api_gate::tests::diagnostics_paths_cannot_return_to_the_compiler`; `tcl-compiler-it` `unit_p01::var_command::self_dispatch::w308_tp_root_class_spellings_639` (item 639, oracle-checked); and four `RuleSet` contract tests in `tcl-compiler-it` `unit_p04::rule_set_tests` (a site rule reports at its command, reads the enclosing event, does not run when it does not apply; a unit rule reports with the analysis). The first run of these found that the hooks read only a supplied resolved input, so a plain `analyse` ran no rule; they now read the walk's.
- Deleted: none. Item 499: no test touched here reads private state.

## Evidence

- Done when: `rust/tcl-diagnostics` builds (`cargo check --workspace --all-targets` clean on the merged tree). Measurement (item 90): with `tcl-codegen`'s tests built, a one-line edit to `tcl-diagnostics/src/analyser/bounds_checks.rs` and `cargo test -p tcl-codegen --no-run` recompiled nothing (0.2 s); at item 256 the same edit (then in `tcl-compiler`) recompiled `tcl-compiler`, `tcl-native-plan` and `tcl-codegen` (1 min 10 s), and the design's figure was 9 crates and 2–6 minutes. An analyser edit now rebuilds only `tcl-diagnostics` and the 41 crates that depend on it; nothing below it and no code generator. The release-latency, VM benchmark and peak-RSS measurements are CI-only and were not taken (as for items 252 to 256).
- Gates on the merged tree (`origin/work` merged 5 December 2026, `88dd1e9fc4`): `make xtask-gates` 50 of 50, `owner-resolution` included (item 639). `cargo xtask module-layers`: OK, 29 modules, 4 back-edge references in 1 pair (`body_analysis_capsule` → `optimiser`, item 284's).
- `cargo clippy --workspace --all-targets -- -D warnings`: one finding from this item, `must_use_candidate` on the newly public `tcl_binding::stubs::matches_marker`; fixed in the close-out (`#[must_use]`). Clippy was not rerun after the fix (the owner asked for no further full runs; disk was at its limit).
- `cargo test -p xtask`: the four known failures only (`catalogue_callers` allowlist, two `owner_resolution source_routes_*`, `a_hoisted_test_module_belongs_to_its_parent`). `cargo test -p tcl-diagnostics -p tcl-binding -p tcl-model`: 278 (1 ignored), 341 and 53 passed; one `tcl-binding` doc-test (`registry_invocation::normal_representation`, unresolved `FactView`) fails and is not this item's (the file is unchanged since item 253).
- `-it` suites (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures compared by test name with item 283's runs:

  | Suite | 283 | HEAD | HEAD-only | Fixed |
  |---|---|---|---|---|
  | `tcl-compiler-it` | 1,577 | 1,577 | 0 | 0 |
  | `tcl-codegen-it` | 111 | 111 | 0 | 0 |
  | `tcl-vm-it` | 42 | 42 | 0 | 0 |
  | `tcl-lsp-it` | 1,380 | 1,380 | 0 | 0 |
  | `tcl-lsp-server-it` | 37 | 36 | 1 | 2 |

  The `tcl-lsp-server-it` first run failed to link (the shared disk filled); the rerun is the one above. Fixed: `opened_workspace_symbols_use_live_text_1854` and `workspace_scan_indexes_closed_files_for_workspace_symbols` (timing-sensitive). HEAD-only: `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method` (symbols list `greet` for a `-effect configuration` pack member). Its sibling `a_pack_declared_member_spelling_reaches_every_provider` already fails at 283. The rerun alone was stopped before it finished (the shared target directory kept rebuilding under item 284's session, and the owner parked the effort), so whether it is this item's is not confirmed; see *Leftovers*.
- Not run: the CLI diagnostic-output comparison and the `tcl dis` bytecode comparison on item 255's 39 files. The "before" diagnostic outputs exist (the item-283 CLI over 185 files: the 39-file corpus, `tests/` and `samples/`), but building the HEAD CLI did not fit the remaining disk and the owner's request to stop further full runs. The moved code changed only paths apart from item 639 and the rule hooks (which do nothing without a registered set); the five `-it` suites, which assert diagnostics, are unchanged apart from the one test above.
- Visibility: 60 items widened to `pub` in `tcl-compiler` (5 re-exports besides), none for a test; no `#[doc(hidden)]`.
- The work shared one target directory with item 284's session. Files changed since the base were touched before each build so cargo rebuilt them from this checkout.

## Departures from the design

1. **`tcl-compiler` stands in for `tcl-unit`.** The design puts the crate above `tcl-unit`, which does not exist yet; item 258 swaps the edge.
2. **`source_graph` stays whole in `tcl-compiler`.** It reads the report through `BodyReport` instead of `AnalysisResult`, so no "`AnalysisResult` half" had to move; `object_types` does the same.
3. **`irules_event_checks` moved with the analyser** for now; item 285 moves it to `tcl-irules`.
4. **The rule interfaces differ in detail.** They take `FactView` rather than `&CommandRegistry`, and `ResolvedAnalysisInput` as the environment (there is no `ResolvedEnvironment` type). `SiteContext` has no `scope_path` and adds `command_token`. Registration is by `Analyser::with_rules`; the design's "take the rule set from the resolved environment's catalogue entry" is item 285's.
5. **The analyser-to-optimiser edges** (the elimination scans, `collect_textual_var_references`, `collect_rmw_hidden_reads`, `eq_ne_compares_as_strings`) were first widened in place; item 284 then moved them to `tcl_compiler::source_reads` and `tcl_analysis::literal_numbers`, as the design asks, so the analyser names no optimiser module.
6. **`writes_externally_read_special_variable` is a `FunctionUnit` method**, not a `tcl-binding` function: it reads the unit.
7. **`test_oo_grammar`** (a `#[cfg(test)]` helper) moved with the analyser.

## Leftovers

- **Item 661:** swap `tcl-diagnostics`'s `tcl-compiler` edge for `tcl-unit` when item 258 builds it, and drop the `tcl-compiler` edge from consumers that now name only `tcl-diagnostics`.
- **Item 285** (unchanged): move `irules_checks` and `irules_event_checks` to `tcl-irules` on the rule interfaces, and register the set in every entry point.
- The isolated server test and full historical output comparisons are pending. See the rerun below.
- Not this item's: the `tcl-binding` doc-test above.

## Comparison inputs

The corpora, scripts and item 283 baseline outputs for the `dis`, diagnostic and optimise comparisons are in [crate-split-comparisons](../crate-split-comparisons/README.md).

## Parked-check rerun

On 5 December 2026 the rerun compared the item 283 CLI (`b22f650b07`)
with `work` as fetched at `4aaab76deb`. The branch advanced to include item
258 while the checks ran. The bytecode, Clippy and xtask results are for the
earlier checkout. A fresh CLI build at `0250cdd1`, after item 258, reproduced
item 663 on the original input in all three dialect selections and on the
reduced fixture under Tcl 9.0.
The runs used Rust 1.100.1, a shared target directory, four Cargo build jobs,
test-profile incremental compilation disabled, and `RUST_MIN_STACK=67108864`
for the output comparisons.

- **CLI diagnostics.** Stopped on the missing `T100` at line 14, column 17
  of Tcl 9.0.4's `library/foreachline.tcl`. The archived item 283 output
  includes `T100` and `W103`. The rerun retained `W103` and lost `T100`
  with auto dialect and with explicit Tcl 8.4 and 9.0. See the reduced
  [item 663 fixture](../663/open-path.tcl).
- **Bytecode.** All 156 `tcl dis` outputs matched on a reconstructed
  39-file selection across Tcl 8.4, 8.6, 9.0 and 9.1. The recovered
  historical manifest differs, so its full comparison is pending.
- **Clippy.** `cargo clippy --workspace --all-targets -- -D warnings`
  stopped with 18 findings in `tcl-compiler`, including
  `must_use_candidate` and `implicit_hasher` on public APIs.
- **xtask.** `cargo test -p xtask` gave 462 passes and the same four known
  failures. `registry_axes::tests::every_file_is_clean_or_at_its_pin` passed.
- **Pending after the stop.** The full 185-file diagnostic comparison, the
  historical bytecode and CLI optimise comparisons, LSP optimise output,
  the four integration failsets and the isolated server test. The original
  CLI inputs and archived item 283 outputs are available in
  [crate-split-comparisons](../crate-split-comparisons/README.md).

## Recovered-corpus verification

A fresh CLI built from `0250cdd1` was used for the recovered-corpus checks
on `991a005f`, which differs only in the verification notes. The commands
used the recovered manifests and the output archive from item 283
(`b22f650b07`). Both checkout prefixes were normalised to repo-relative
paths because the Tcl source folders were symlinked into the worktree.

| Check | Result at `991a005f` |
|---|---|
| `tcl dis` | 156 of 156 outputs match. All 39 original files were checked under Tcl 8.4, 8.6, 9.0 and 9.1. |
| CLI diagnostics | 256 of 263 outputs match (185 files). Seven outputs on five files lose nine `T100` and four `T101` warnings. |
| CLI optimise | 156 of 156 outputs match, using the original 39 files and four dialects. |
| Workspace Clippy | Exit 101. Three findings in `tcl-lowering` stop the build. See item 664. |
| `cargo test -p xtask` | 461 passed and five failed. The four known tests still fail. The new `retired_api_gate::tests::seeded_violations_are_flagged` failure reproduces alone. The `registry_axes` pin test passes. See item 665. |

The diagnostic deltas are all taint warnings. `foreachline.tcl` loses
`T100` in all three selections. `proc_arg_traits_examples.tcl` loses
three `T100` warnings on helpers with no call in the file.
The two `25-extract-variable` screenshot fixtures each lose one `T101`
on an uncalled procedure. These cases extend item 663's coverage.
`11_minifier_demo.tcl` loses three `T100` and two `T101` warnings on
paths fed by its in-file literal list, the clean-argument case in item 610.
The other diagnostic rows match.

LSP optimise output and the four integration failsets, including the
isolated LSP server test, remain pending after the gate regression.
