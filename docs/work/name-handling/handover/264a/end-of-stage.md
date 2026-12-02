# End-of-stage pass (Now 2 and Now 3)

## The full pass
Run 1–2 December 2026 at the default test profile on `work` (worktree of `36dab73f55`), every `-it` harness with `TCL_REGISTRY_TEST_INSTALL` set empty.
- [x] `cargo fmt --check`: clean (`c6b498c976`, incl. the `unit_support/mod.rs` module order).
- [x] Workspace `cargo clippy --keep-going --workspace --all-targets -- -D warnings -A clippy::assert_is_empty`: clean (`c6b498c976`; tcl-vm-it again after `ec762502d4`). The moves had left about 1,100 errors: items after `crate::install_surfaces()`, 285 `#[allow(unused_imports)]`, dead `src` test hooks, orphaned doc comments of moved tests.
- [x] `cargo test --workspace --doc`: passes.
- [ ] `make xtask-gates`: 4 of the 13 gates that failed at `b850823bb5` still fail; `owner-resolution`, `fixture-ownership`, `parser-ownership`, `walker-ownership`, `crate-layer`, `memo-type`, `grammar-bypass`, `contract-evidence` and `value-transfers` pass (`be67e86e97`). Still failing from 264a: `kcs-index-links` (156 links to moved or deleted tests) and `plan-rows` (item 142's deleted conformance row), both item 548; `file-sizes` (nine new `-it` files over 2000 lines), item 549. Not from 264a: `registry-axes` (`interval_bounds.rs:562-563`, unchanged since `cd01cd4ba5`, newly matched by the registry vocabulary).
- [x] `-it` harnesses, fallback off. No `NOT_INSTALLED` panic remains: tcl-vm-it's older e2e and conformance targets did not install the surfaces, and 2,246 tests failed on the poisoned registry cache; every tcl-vm-it test now installs them (`ec762502d4`). Each remaining failure is pre-existing: in an earlier failing list (`lists/*failing*`, the 264a baselines, column 5 of `registry-test-moves-compiler-tests.tsv`), or failing again with the fallback on in a filtered rerun, or failing in a moved-verbatim integration file. Four pass alone and failed only in the full parallel run: `tcl-lsp-server-it` `global_exclude_glob_filters_only_matching_documents_and_can_be_cleared` and `syncing_a_workspace_pack_makes_an_open_document_analyzable`, `tcl-spectcl-it` `value_transfers::cell_updates::a_route_that_reads_its_target_declares_the_read` and `value_transfers::derived_transfers::each_may_write_declaration_answers_a_may_bind_of_its_target`.
- [x] `cargo xtask conformance` (`tcl-lsp-core-it`, fallback off, jimsh and tclvm present): 485 pass, 440 fail, no install panic, the same counts as at `42c6d119ff`.
- [x] `library_bootstrap_presence::init_auto_path_presence_matches_each_native_core`: passed in nine isolated runs and three full `it_5` runs (fallback off, 4 and 8 threads); not flaky here.

## 118a
- Add a byte-level golden for `registry-dump objects` (the dump now goes through a new serde_json → Json conversion).
- Record `f5-query` start-up time and binary sizes, as the design's table asks.
- Memo gate: add `tcl-bigip-schema` to `semantic_ownership.rs:164`, or record that leaving it out is deliberate. The `REGISTRY:OnceLock` row was deleted.
- Plan line 518 says `tcl-bigip-*` may depend on the schema, but `deny.toml:121` allows only `tcl-bigip-query`. Align one with the other.

## 251/281
- The measurement record is not filled: cold build time, rlib size and latency are missing, and the "compiler edit" row was measured with a registry edit. Measure them, or reopen 251.
- Teach `retired_api_gate` to match grouped `use` imports. (The doctest it missed is fixed in 8710c8dd.)
- The differential oracle `tcl-source/tests/it_4/differential_segment.rs:71,121,169` filters out Sep, Eol and Comment tokens. Restore separator checks across the whole corpus, as its own commit.
- The parser-ownership root never names `tcl-source`. Name a root or reword the done-when.
- Owner sign-off: the ledger moved `MAX_OPTIMISER_WALK_DEPTH` and `site_claims`, which added 11 back-edges.
- `depth_guard.rs:23-24` duplicates `MIN_SOURCE_WALK_STACK`. Import it instead.
- Refresh the design body: the cone is 101 packages, not about 79; there is no `api` module; the `word_expr` tests stayed in the compiler.
- Compare `tcl spec export` output for every bundled pack.
- Item 267: re-audit the moved tests (brief 1 in handoff.md).

## 264a follow-ups
- [x] `tcl-irule-test` `LiveSession::new` panics at `live.rs:345`: filed as item 505 (39 of the 40 `tcl-irule-test-it` tests still blocked).
- [x] `deny.toml` `[bans]` wrappers: `bpf-tcl-ir-it` added to `tcl-compiler`'s list (`be67e86e97`); `tcl-engine-tclvm-it` depends on no banned crate directly.
- [x] `bpf-tcl-ir-it` `a_continued_body_line_is_not_taken_as_literal_geometry` now asserts the refusal (`BadArity` at the event word) and that the one-line body compiles (`d2a0cf5b8a`).
- [x] The 6 `tcl-engine-tclvm-it` failures still fail, as before the move.
- [x] Retired-api-gate owners for moved tests (removed 2 December 2026; see plan item 499): `unit_p13/alias.rs` (`command_table_transitions`), `unit_p13/declared_frame_effects.rs`, `unit_p03/param_traits_command_traits.rs`, `unit_p03/param_traits_resolved_heads.rs` and `unit_p12/unit_scope/call_recording.rs` (`DeclaredSurface`). No other package added any; the stale `original_advice_slot_tests.rs` entry is removed (`d2a0cf5b8a`). All five entries are removed (item 499). `call_recording.rs` was rewritten through a `# tcl-lsp: stub myexpr {value:expr}` declaration (`document_declared_surface`), which gave no lifted call; that stub gap is filed as item 550.
- [x] Compiler waves P01–P13: done.
- [x] P05's 13 disagreeing deletions: item 506. P02 deleted 14 (recorded under 499).
- [x] P03's two `param_traits_*` gate owners: done with P13's, above (2 December 2026).
- [x] P03 `computed_creation_placeholder_preserves_constructed_procedure_holder`: item 504.
- [x] tcl-codegen possible bugs: items 500–502 (502 also covers the release-compiled mark).
- [x] P08 `cfg_builder/execution_regions.rs` fixture panic: item 503.
- [x] tcl-vm: landed and reviewed (the README); bugs in items 520–527.
- [x] P04 sample: 18 of the 136 group deletions read. Four had a public half, restored in `unit_p04/restored_public_observations.rs` (`d2a0cf5b8a`): W125 on an orphaned `finally` and its withdrawal by `interp alias`, the 9.0 `${a{b}}` reference, per-item versus whole analysis under a retained 8.4-grammar input, and own and inherited `my` selectors. The report self-comparison is already covered by `authenticated_report.rs`; the other 13 assert only private state (`collect_event_bodies`, `is_widget_path`, `inspect_conditional_variable_source`, `OriginalClassCallSource`, `fragment_needs_original_source_owner`, `original_source_segment`, `original_keyword_slot_is_absent`, `current_capture`, `ReportBodyInventory`, the analyser's report request). The `analyse_dispatch` abstention: item 512.
- [x] P04 `unit_p04` unused imports: removed with the clippy pass (`c6b498c976`).
- [x] tcl-vm `it_5/script_oracle.rs` scratch files: per-process, per-release names, removed after each case (`ec762502d4`).
- [x] tcl-vm-it at the default profile: 2,287 pass, 60 fail, all pre-existing; `library_bootstrap_presence` not flaky (above).
- [x] tcl-codegen and the P04/P07/P08/P10 harnesses at the default profile: run above.
