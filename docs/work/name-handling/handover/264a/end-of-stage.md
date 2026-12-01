# End-of-stage pass (Now 2 and Now 3)

## The full pass
- Workspace clippy, `make xtask-gates`, doctests (`cargo test --doc`), and failsets against the pre-split baselines.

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
- `tcl-irule-test` `LiveSession::new` panics at `live.rs:345`. `logical_file_recipe` (`tcl-vm/src/interp/logical_file_source.rs`) hard-codes `C(V9_0)`, but the session host is `tcl9.1`. Both have been in the tree since cd01cd4ba5. Switching the host to 9.0 still leaves `ProtocolUnavailable` and native string cache origin failures. 39 of the 40 `tcl-irule-test-it` tests are blocked, so the rewritten tests are not yet checked. File it as a plan item.
- `deny.toml` `[bans]` wrapper lists: add `bpf-tcl-ir-it`, and the new dependencies of `tcl-engine-tclvm-it`.
- `bpf-tcl-ir-it` `a_continued_body_line_is_not_taken_as_literal_geometry` is a weak substitute (it only checks for no panic). Strengthen it or record it under 499.
- 6 `tcl-engine-tclvm` tests failed before the move too, and still fail (three of them were rewritten).
- 264a P13 added the moved `alias` (`command_table_transitions`) and `declared_frame_effects` (hand-built `DeclaredSurface`) test files to `retired_api_gate.rs` as owners. Rewrite those tests or confirm the owner entries. Check whether other packages added more.
- Compiler waves: wave 1 is P01–P04 (sonnet). Next are P05–P08, then P09–P12 (opus), once the build lock frees up.
- P05 deleted 232 (estimate 164), incl. 13 where the public probe disagreed with the private lattice (module-lattice opacity/targets). Review those 13 as possible real bugs at end of stage. P02 deleted 14.
- P03 deleted 68, rewrote 49. Added retired-api-gate owners `param_traits_command_traits.rs` and `param_traits_resolved_heads.rs` (DeclaredSurface); confirm or rewrite along with P13's.
- P03: remaining src lib test `handlers::constructed_projection_tests::computed_creation_placeholder_preserves_constructed_procedure_holder` fails (`::a:::${ns}::C` vs `::a::${ns}::C`); check against baseline, maybe a real bug.
- tcl-codegen possible bugs (in 499): no compiled unit for proc body `variable {*}{v 1}` / `global {*}{v w}` on 8.5+ (tclsh compiles); none for `[lrange "A\u0000B" 0 end]` on 8.6; `opaque "first"` source_span ends 1 byte short of lexer span; release-compiled mark only on invoke (two classifier tables deleted). File as plan items.
- P08 (paused, draft in 264a-wip/p08.patch): cfg_builder/execution_regions.rs 12 tests fail at baseline because fixture_id(.., "::p") panics 'authored fixture body "::p" absent'; fixture or lowering bug, own task.
- tcl-vm (paused, 538 left; batch 5 in 264a-wip/tcl-vm.patch): the patch deletes 399 tests that merely failed to compile after auto-port. Review each for a script-level observation before applying; 409 deletions for tcl-vm total is too many to accept unreviewed. native_numeric_ops (91) unstarted: use expr/format vs tclsh 8.4-9.1.
- P04 (done, a80d3ca146) deleted 132 tests as a group with no per-test public-rewrite attempt (authenticated_report, interp_visibility, input, original_definer, scope consts, types::original_*, per_item, class_hierarchy metadata). Review a sample for public observations. File as a plan item: `analyse_dispatch` abstains on `namespace eval ::NS {oo::class create C {...}; set c [C new]; $c go}` and on a constructor reached through `namespace import`, which the removed private `classify_rhs` resolved.
- P04: `unit_p04` has unused imports; clean them at the end-of-stage clippy pass.
- tcl-vm `it_5/script_oracle.rs` (io and jim groups) writes and deletes fixed-name files under `/tmp`; give each case a unique temp path so parallel or sharded runs can't collide.
- tcl-vm review runs used `CARGO_PROFILE_TEST_OPT_LEVEL=0` with `RUST_MIN_STACK=268435456` because of memory; re-run `tcl-vm-it` at the default profile in the end-of-stage pass. `library_bootstrap_presence::init_auto_path_presence_matches_each_native_core` failed once in the first pass and passed since: check for flakiness.
- tcl-codegen and the P04/P07/P08/P10 harness runs also used `-j 1` or opt-level 0 under memory pressure; the end-of-stage pass runs every `-it` harness at the default profile.
