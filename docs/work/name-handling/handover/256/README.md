# Item 256: the `tcl-native-plan` crate

**[completed]** 5 December 2026. Started 4 December 2026 from `de3d6b298e` (`origin/work`, item 255 completed). The design is [step 11 of the compiler split](../../../../design/compiler/crate-split/11-tcl-native-plan.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md). Item 632 (`mixed_region_plan` and `MixedPlans`) is folded in. Related handovers: [255](../255/README.md), [254](../254/README.md).

Done when (plan): `rust/tcl-native-plan` builds, `tcl-codegen` names it rather than those `tcl_compiler::` paths (`bpf-tcl-ir` drops its edge instead, item 464), and the step's measurement record (item 90) is filled.

## As built

Commits `6100d07279` (the move and the consumer rewrite), `1f7793bac1` (gates, ledgers, `original_slots`, host lockfiles) and the close-out commit (`git log --grep "item 256"`). Item 292 (`tcl-compile`) landed between them; its drivers name `tcl_native_plan::` too.

- **What moved into `rust/tcl-native-plan`** (29 files, about 15.1k lines, as they were apart from paths): `native_lowering`, `common_aot_plan`, `native_integer_proof`, `backend_registry`, `representation_plan`, `codegen_helpers`, `compile_84` and `mixed_region_plan` with its `MixedPlans` extension trait and `MixedRegionPlanAvailability` (item 632). `var_escape::original_slots` (the retained native-frame slot and the declared-argument read bridge) moved too, as `tcl_native_plan::original_slots`: after the move only the AOT plan read it, and its bridge is a trait implemented on a `tcl-binding` type, which the owner-resolution gate cannot route across crates. `compile_84` and `native_integer_proof` stay `#[doc(hidden)] pub mod`, as they were; no new hidden item.
- **`target_contract` is `tcl_model::target_contract`** (O9). It imports only `std` and the registry's `SemanticOperationId`; `bpf-tcl-ir` names it there and gains no native-plan edge.
- **The crate sits above `tcl-compiler`.** `common_aot_plan`, `native_integer_proof` and `native_lowering::elide` read `compilation_unit` and `var_escape`, which go to `tcl-unit` with item 258, and nothing left in `tcl-compiler` names a native-plan module. So `tcl-native-plan` depends on `tcl-compiler` as a stand-in for `tcl-unit` (layer 4a, rank 9; `tcl-compiler` stays rank 8). `module-layers` found no back-edge from these modules (nothing in the compiler named them).
- **Dependencies:** `tcl-compiler`, `tcl-analysis`, `tcl-lowering`, `tcl-binding`, `tcl-model`, `tcl-values`, `tcl-source`, `tcl-names`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `tcl-bytecode-tables`. No features, no dev-dependencies, no edge to `tcl-catalogue`.
- **Visibility.** One field widened: `compilation_unit::UnitCallerScope::proc_binding_trust` (`pub(crate)` to `pub`), which `common_aot_plan` reads. No item was widened for a test. `DeclaredArgumentIncomingRead`, `OriginalNativeFrameSlot::from_entry` and `matches_current_activation` stay `pub(crate)` because they moved with their only consumer.
- **Consumers** name `tcl_native_plan::<module>` directly: `tcl-codegen`, `tcl-compile`, `tcl-explorer`, `tcl-codegen-it` and `tcl-compiler-it` gained the edge; `bpf-tcl-ir` gained `tcl-model`. `tcl-registry` changed one doc comment.
- **Ledgers and gates.** `crate-layers.tsv` (`tcl-native-plan	4a	9	generic`) and `crate-roles.tsv`; `deny.toml` regenerated; the layering owners list the crate's allowed dependencies (with `tcl-compiler` marked as the stand-in for `tcl-unit`) and `LEGACY_PROTECTED`, the analysis and grammar source scans and `ANALYSIS_TIER_ROOTS` name it. `module-layers.tsv` drops the eight native-plan rows and the `target_contract` row (report: 41 modules, 43 back-edge references in 13 pairs, unchanged pairs). `retired-api-gate` rejects `tcl_compiler::` for the eight modules, `target_contract` and `var_escape::original_slots` (one-line `anywhere(..)` needles; the three `native_lowering::cells` needles they subsume are gone). The owner-resolution manifest's two `OriginalInvocations` rows name `tcl-native-plan`, and the declared-argument bridge row names `tcl_native_plan::original_slots`. The walker, parser-review and split-test ledgers, `test-cleanup.tsv`, the name-resolution proof page, `project-layout.md` (new row; the `tcl-compiler` row loses the native plan), `wasm-codegen.md` and the step-11 design follow the files. Five host lockfiles gained the package (additions only). Historical records (file-split plans, pause handovers, validation rosters, build-time measurements) keep the paths they were taken at.

## Tests

- Inline tests moved with their files unchanged apart from paths: 65 `#[test]`s in `rust/tcl-native-plan/src` and the 6 of `target_contract` in `tcl-model` (`cargo test -p tcl-native-plan -p tcl-model`: 65 and 53 passed).
- Rewritten (1 file): `tcl-compiler-it/tests/it_4/unit_p11/native_integer_proof.rs` called `prove_native_integer_adds`, a `#[cfg(any(test, feature = "test-support"))]` wrapper in the moved module. The wrapper is deleted; a local helper in the test looks the function up and calls the public `prove_native_integer_adds_for_body`. No assertion changed. (Keeping the wrapper would have needed a dev-feature edge onto `tcl-native-plan/test-support` from a test crate.)
- Path-only rewrites: 9 `tcl-compiler-it` files, 5 `tcl-codegen-it` files, and fixture lines in `retired_api_gate` and `segmentation_drift` tests. None changes an assertion.
- New: `retired_api_gate::tests::native_plan_paths_cannot_return_to_the_compiler`.
- Deleted: none. Item 499: no test touched here reads private state.

## Evidence

- Done when: `rust/tcl-native-plan` builds; `cargo tree -p tcl-native-plan -e normal` has 75 crates (24 workspace crates) and no `tcl-catalogue`. `tcl-codegen` and `tcl-compile` name no `tcl_compiler::` path for the moved modules (`retired-api-gate` passes); `bpf-tcl-ir` names `tcl_model::target_contract` and has no `tcl-native-plan` edge. 35 workspace crates depend on `tcl-native-plan` (normal and dev edges). `cargo xtask module-layers`: 41 modules, 43 back-edge references in 13 pairs (before: 50 modules, the same 43 references; the eight native-plan rows and `target_contract` had none).
- Gates on the merged tree (`origin/work` merged 5 December 2026): `make xtask-gates` 48 of 50. The two failures are not this item's and fail on `origin/work` too: `owner-resolution` on `analyser/diagnostics/var_command/method_resolution.rs` (item 639) and `file-sizes` on `tcl-compiler/src/optimiser/elimination.rs` (2,080 lines). An intermediate run also reported `owner-resolution` on `DocumentPathAdmission::capture`; it was fixed upstream before the final run. `make check-host-lockfiles` passes.
- `cargo clippy --workspace --all-targets -- -D warnings`: one finding, not this item's: `must_use_candidate` on `tcl_codegen::codegen::emitter::module_manifest` (item 292's split). With that one function annotated locally (not committed), every other target is clean.
- `cargo test -p tcl-native-plan -p tcl-model`: 65 and 53 passed. `cargo test -p xtask`: five failures, none from this item: the four item 255 recorded and `retired_api_gate::tests::driver_paths_cannot_return_to_the_emitters` (item 292's needle `codegen::wasm::SemanticOptimisation` does not match its own fixture line).
- `-it` suites (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures compared by test name:

  | Suite | Base | HEAD | HEAD-only | Fixed | Note |
  |---|---|---|---|---|---|
  | `tcl-compiler-it` | 1,579 | 1,577 | 0 | 2 | two `flow_sensitive_narrowing` tests fixed upstream |
  | `tcl-codegen-it` | 111 | 112 | 1 | 0 | see below |
  | `tcl-vm-it` | 42 | 42 | 0 | 0 | identical set |
  | `tcl-lsp-it` | 1,380 | 1,380 | 0 | 0 | identical set |
  | `tcl-lsp-server-it` | 39 | 40 | 3 | 2 | the three pass alone |

  Bases: item 117b's runs for the compiler, codegen and VM suites, and the `now4` runs for the LSP suites. The `tcl-codegen-it` HEAD-only failure, `inliner_containment::no_production_source_calls_the_procedure_inliner`, finds `tcl_compile::inlining::inline_module` in a fixture line of `xtask/src/retired_api_gate.rs` that item 292 added. The three `tcl-lsp-server-it` ones (`library_indexing_public::a_versioned_require_indexes_the_release_it_asks_for`, `navigation_public::workspace_symbol_finds_a_symbol_in_an_unopened_indexed_file`, `spec_packs_public::a_wish_document_reads_the_workspace_packs_like_any_other`) pass when rerun alone. So no failure appears because of this item.
- Bytecode: `tcl dis` from the `tcl` CLI built at HEAD against item 255's outputs, on the same 39 files (tcllib modules and Tcl's own library) for 8.4, 8.6, 9.0 and 9.1: 156 of 156 outputs identical (723 bytecode units).
- Measurement (item 90): after a one-line edit to `tcl-native-plan/src/common_aot_plan.rs`, `cargo test -p tcl-native-plan --lib --no-run` recompiled 1 crate (2.4 s). After an edit to `tcl-compiler/src/analyser/bounds_checks.rs`, `cargo test -p tcl-codegen --no-run` recompiled `tcl-compiler`, `tcl-native-plan` and `tcl-codegen` (1 min 10 s); the design's "no codegen crate" needs `tcl-unit` (item 660) and step 12. The release-latency, VM benchmark and peak-RSS measurements are CI-only and were not taken (as for items 252 to 255).
- The suites shared one target directory with item 292's concurrent session. Source files that differed between the two checkouts were touched before each run so cargo rebuilt them from this checkout.

## Departures from the design

1. **`tcl-compiler` stands in for `tcl-unit`.** The design puts the crate above `tcl-unit`, which does not exist yet; item 258 swaps the edge.
2. **No `RegionPolicy` trait.** `mixed_region_plan` moved into this crate (item 632), so its edges to `backend_registry` and `representation_plan` are internal.
3. **`original_slots` moved here**, not to `tcl-unit`: it has no other consumer.
4. **The `prove_native_integer_adds` test wrapper is deleted** rather than carried behind a `test-support` feature.
5. **No `api` module.** The hidden items keep their attributes for item 283.

## Leftovers

- **Item 660:** swap `tcl-native-plan`'s `tcl-compiler` edge for `tcl-unit` when item 258 builds it, and re-measure the analyser-edit rebuild.
- **Item 283** (unchanged): the hidden items, `compile_84` and `native_integer_proof` among them, become named API.
- Item 292's session: the `driver_paths` retired-gate test and the `inliner_containment` fixture hit, and `module_manifest`'s `must_use` (above).
