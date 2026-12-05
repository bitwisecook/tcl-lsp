# Item 254: the `tcl-lowering` crate

**[completed]** 4 December 2026. Started 4 December 2026 from `09204a1e55` (`origin/work`, item 253 completed and its follow-ups renumbered). The design is [step 9 of the compiler split](../../../../design/compiler/crate-split/09-tcl-lowering.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Related handovers: [253](../253/README.md), [252](../252/README.md).

Done when (plan): `rust/tcl-lowering` builds, `tcl-debugger` and item 272's VM test crate depend on it rather than on `tcl-compiler`, and the step's measurement record (item 90) is filled.

## As built

Commits `f2ee3a8636` (the move and the consumer rewrite), `bea11a2dca` (crate layers, `deny.toml`, layering owners, host lockfiles), `d2d5e06fc8` (ledgers, gates and docs) and the close-out commit (`git log --grep "item 254"`).

- **What moved into `rust/tcl-lowering`** (116 files, as they were apart from paths, visibility and doc comments on widened items): `lowering`, `lowering_hooks`, `cfg_builder`, `cfg_layout`, `loops`, `ssa` with `ssa::uses`, `memory_ssa`, `state_ssa`, `cell_state_ssa`, `effect_ssa`, `def_use`, `slot_allocation`, `const_subst`, `subst_nocommands`, `specialise_factories`, `var_observability`, `native_byte_compilation`, and `deferred_writes` as a private module. These are the rows `module-layers.tsv` assigned to `tcl-lowering`. `world_state_ssa` stays in the compiler (item 255).
- **Back-edges cleared** (`module-layers` before: `tcl-lowering` 11 references in 6 pairs):
  - `ssa::source_view` → `compilation_unit`: the unit-reading half (`analysis_definitions`, `source_selectors`, `OriginalSourceSsaDefinitionName` and `original_source_definition_for_body`) is now `tcl_compiler::ssa_source_view`. `original_source_definition_for_body` is a method of the extension trait `ssa_source_view::UnitSourceView`, implemented for `tcl_lowering::ssa::SsaSourceView`, which gained a `point()` accessor. `original_written_source_variable_name` stays with the view in `tcl_lowering::ssa`.
  - `ssa` → `compilation_unit`: `function_source_entry` and `conditional_function_source_entry` moved into `tcl_lowering::ssa` (`ssa/source_entry.rs`).
  - `ssa::defs` → the unit: `refreshed_bases` takes the invocation-metadata context as a lazy closure; the analyser's `phi_undef` passes `|| function.invocation_metadata_context(registry)`, so it is evaluated only when it was before.
  - `lowering` → `value_transfer`: `literal_token_value` and `recorded_word_value` moved to `tcl_lowering::word_values`, with their inline test.
  - `ssa::instance_options` → `taint`: `InstanceClassState` is `tcl_model::class_factories::InstanceClassState`.
  - `cfg_builder::escape`: `transitive_escape_frame_sources` is generic over the maps' hashers (clippy's `implicit_hasher` on the now-public function); `var_escape::interprocedural` names the map type for inference.
- **Dependencies:** `tcl-binding`, `tcl-source`, `tcl-names`, `tcl-values`, `tcl-model`, `tcl-expr`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-cmd-core`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `tcl-ir`, `bitflags`, `rustc-hash`. No features, no dev-dependencies, no edge to `tcl-catalogue`.
- **Visibility.** About 87 declarations were widened to `pub`: 71 items, 5 fields and 4 re-export lines in the moved files (found by diffing each renamed file against its base), and the 7 items that moved between modules (`literal_token_value`, `recorded_word_value`, `function_source_entry`, `conditional_function_source_entry`, `original_written_source_variable_name`, `refreshed_bases`, `InstanceClassState`). Each carries a doc comment (`#![deny(missing_docs)]`). Nothing was widened for a test. No `api` facade (item 603 covers binding; this item's follow-up covers lowering).
- **Consumers** name `tcl_lowering::<module>` directly: `tcl-compiler`, `tcl-compiler-it` (153 files), `tcl-codegen` (16) and `tcl-codegen-it` (28), `tcl-vm-it` (27), `tcl-explorer`, `tcl-lsp-db` and its `-it`, `bpf-tcl-ir` and its `-it`, `tcl-cli`, `tcl-vm-cli`, `tcl-spectcl`, `tcl-ide-assist`, `tcl-ide-edit`, `tcl-ide-format`, `tcl-ide-views`. 17 manifests gained `tcl-lowering`. `tcl-vm-it` dropped `tcl-compiler`. `tcl-debugger` dropped `tcl-compiler`, which it never used, and does not gain `tcl-lowering` (only a doc comment named the module). Doc comments in `tcl-ir`, `tcl-lsp-server`, `tcl-fuzz`, `bpf-tcl` and `f5-xc` were rewritten without a new edge.
- **Ledgers and gates.** `deny.toml` regenerated; `crate-roles.tsv` has `tcl-lowering	generic`; `crate-layers.tsv` puts it at layer 4a, rank 6, with `tcl-compiler` at rank 7; the layering owners list its allowed dependencies, and the analysis and grammar source scans name it. `module-layers.tsv` drops the 18 moved rows and renames `ssa::source_view` to `ssa_source_view`; `module-back-edges.tsv` is regenerated (10 rows gone). `ANALYSIS_TIER_ROOTS` includes `rust/tcl-lowering/src`, so `value-transfers` and `registry-axes` keep their pins on the moved files; the generated `registry-axes.md` and `value-transfers.md` are regenerated. `retired-api-gate` rejects `tcl_compiler::<module>` for the 18 moved modules and the five moved item paths (one-line `anywhere(..)` needles). The owner-resolution manifest names the new crate and modules; ten of its rows now read `pub` where the owner was widened. The walker, memo, grammar and parser ledgers, the name-resolution proof pages, the glossary and the architecture docs name the new paths. `test-cleanup.tsv` lists `tcl-lowering`'s 83 candidate modules under its own crate. `project-layout.md` has a `tcl-lowering` row. The eight host lockfiles gained the package (additions only). The plan's item-602 link fragment, broken by the renumber commit, is fixed.

## Tests

- Inline tests of moved files moved with them unchanged apart from paths: 118 `#[test]`s in `rust/tcl-lowering/src` (`cargo test -p tcl-lowering --lib`: 118 passed).
- One test moved between files: `a_recorded_word_has_the_value_tcl_substitutes` from `tcl-compiler/src/value_transfer/tests.rs` to `tcl-lowering/src/word_values.rs`, with the functions it tests. It calls only the public decoder.
- Path-only rewrites: 229 test files under `tests/` or an `-it` crate (153 in `tcl-compiler-it`, 28 in `tcl-codegen-it`, 27 in `tcl-vm-it`, the rest in `bpf-tcl-ir-it`, `tcl-lsp-db-it` and inline test modules). Four `it_3`/`unit_p10` SSA test files import `tcl_compiler::ssa_source_view::*` for the moved queries. None changes an assertion. Item 499 cleanup: no test touched here reads private state, so none was deleted.
- `retired_api_gate::tests::lowering_paths_cannot_return_to_the_compiler` (new) checks the needles.

## Evidence

- Done when: `rust/tcl-lowering` builds; `cargo tree -p tcl-lowering -e normal` has 66 crates (20 workspace crates) and no `tcl-compiler` or `tcl-catalogue`, with dev edges too. `tcl-vm-it` depends on `tcl-lowering` and not on `tcl-compiler`; `tcl-debugger` on neither. `cargo xtask module-layers`: before, `tcl-lowering` had 11 references in 6 pairs and the report read 92 modules, 121 references in 34 pairs; after, `tcl-lowering` has no back-edges and the report reads 74 modules, 93 references in 24 pairs.
- `make xtask-gates` on the merged tree (`work` at `c18f0d845b` plus this item): 50 of 50. Before item 290's latest commits merged, `owner-resolution` failed only on their `DocumentPathAdmission` row; it now passes.
- Workspace `cargo clippy --all-targets -- -D warnings` on the merged tree: clean. (Before item 290's latest commits, five of their files failed pedantic lints; with those allowed locally, uncommitted, every other target was clean.)
- `check-host-lockfiles` and `check-name-resolution-proofs`: pass.
- `cargo test -p xtask`: four failures, none from this item: the three item 253 recorded, and `catalogue_callers::tests::the_allowlist_is_sorted_unique_and_explained` (a duplicate `ALLOWED` entry already present at `09204a1e55`).
- `-it` suites at HEAD (`d2d5e06fc8`; `RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures compared by test name against item 253's runs:

  | Suite | Item 253 | HEAD | HEAD-only | Fixed | Note |
  |---|---|---|---|---|---|
  | `tcl-compiler-it` | 1,582 | 1,579 | 0 | 3 | |
  | `tcl-codegen-it` | 108 | 111 | 6 | 3 | the six `wasm_execute` tests fail identically at the base `09204a1e55` |
  | `tcl-vm-it` | 58 | 42 | 2 | 18 | the two `stale_replay` tests fail identically at the base |
  | `tcl-lsp-it` | 1,380 | 1,380 | 0 | 0 | identical set |
  | `tcl-lsp-server-it` | 39 | 36 | 1 | 4 | passes when rerun alone at HEAD |

  Item 253's sets were taken at `d0838a1e7e`; 57 upstream commits (`tcl-vm` 20 files, `tcl-vm-it` 7, the LSP lane) landed before this item's base, and the session's host tools were reinstalled. Each HEAD-only failure was rerun: the `tcl-lsp-server-it` one (`command_refinement_workspace_public::package_source_command_requires_an_inherited_package_edge`) passes alone; the six `tcl-codegen-it` `it_5::wasm_execute` tests (wasmtime: ``unknown import: `tcl::tcl_codegen_call_frame_alloc` has not been defined``) and the two `tcl-vm-it` `it_5::command_mutation_deopt_e2e::stale_replay` tests (`top_level_dict_fold_replay_skips_stale_verification_and_payload`, `top_level_fold_replays_after_a_specialised_write_trace_mutates_its_binding`) fail the same way in a worktree at `09204a1e55`. So no failure appears only because of this item.

- Bytecode: `tcl dis` from the `tcl` CLI built at the base `09204a1e55` and at HEAD (`d2d5e06fc8`), on item 253's 39 files (tcllib modules and Tcl's own library) for 8.4, 8.6, 9.0 and 9.1: 156 of 156 outputs identical (723 bytecode units).
- Measurement (item 90): after a one-line edit to `tcl-lowering/src/cfg_builder/mod.rs`, `cargo test -p tcl-lowering --lib --no-run` recompiled 1 crate (`tcl-lowering`, 7 s), as the design expects; 69 workspace crates depend on `tcl-lowering` (normal and dev edges); its normal cone is 66 crates. The release-build latency, VM benchmark and peak-RSS measurements are CI-only and were not taken (as for items 252, 253 and 279).

## Departures from the design

1. **`ssa::source_view`'s unit half is `tcl_compiler::ssa_source_view`, not `tcl-unit`.** `tcl-unit` does not exist yet (item 258). The SSA-only half stays in `tcl_lowering::ssa`; `original_source_definition_for_body` became the extension-trait method `UnitSourceView::original_source_definition_for_body`.
2. **The word decoders went to `tcl_lowering::word_values`**, not to `tcl-values` or item 117: they read binding's recorded words.
3. **`refreshed_bases` takes a closure** for the invocation-metadata context instead of reading the unit's function.
4. **No `tcl_lowering::api`.** The module tree is kept and items crossing the boundary are `pub` (about 87), as item 253 did.
5. **`tcl-debugger` depends on neither crate.** It never used `tcl-compiler`; adding an unused `tcl-lowering` edge would serve no code.
6. **`ssa::uses` moved with `ssa`**, as item 253's handover recorded; the design's "without `ssa::uses`" no longer applies. `loops` joined the crate because `module-layers.tsv` placed it there.
7. **`SsaSourceView::point()`** is a new accessor the extension trait needs; `transitive_escape_frame_sources` is generic over hashers.

## Leftovers

- **Item 612:** `tcl_lowering::api` and narrowing the about 87 widened items.
- **Item 613:** move `tcl_compiler::ssa_source_view` into `tcl-unit` with item 258.
- **Item 614:** the `tcl-vm-it` and `tcl-codegen-it` failures that appeared upstream between item 253's runs and this item's base, and the `catalogue_callers` allowlist duplicate.
- **Item 602** (unchanged): seven of item 253's 21 unregistered owner-resolution routes now have their consumer in `tcl-lowering` (`lowering::declarations::class_members`, `lowering::script_bodies::const_map`, `lowering::installed_bodies`, `cfg_builder::global_write_info`, `cfg_builder::summary_candidates`, `deferred_writes::supplied`) or in `tcl_compiler::ssa_source_view::source_selectors` (formerly `ssa::source_view::source_selectors`); restoring them names those modules.
