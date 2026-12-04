# Item 292: `tcl-codegen` splits into emitters and `tcl-compile`

**[completed]** 4 December 2026, for the split; the `cargo tree` and rebuild lines of "done when" wait for items 257 and 258 (follow-up item FOLLOWUP). Started from `de3d6b298e` (`origin/work`). The design is [292-codegen.md](../../../../design/build-time/292-codegen.md); the owner decision of 26 November 2026 split `tcl-codegen` in two. Item 256 (`tcl-native-plan`) ran at the same time in another session; its wip had landed on `work` by this item's first merge, so the native-plan paths below are its.

Done when (plan): `cargo tree -p tcl-codegen -e normal` lists no `tcl-diagnostics`, `tcl-optimiser` or unit crate; consumers that need only emitters depend on `tcl-codegen` alone; and an analyser edit rebuilds neither crate.

## As built

Commits: `5835a7c071` (the move), `dfaf372db0` (consumers, ledgers, gates), `72a60d87a3` (pages workflow copy), `cc582336e6` (the `codegen::helpers` façade), `4b8598e57c` (gate fixture, design as built), the merges `4099483810` and `96f658fd45`, and the close-out commit (`git log --grep "292"`). The two `wip 292` commits carry the session trailers.

- **`rust/tcl-compile`** (new; 32 files, 11.3k lines with tests): `compile_service` (with `application_input`, `native_procedure_source` and its unit tests) and `inlining`, moved as they were apart from paths. The integration test `wasm_real_link` and its `common`/`support` fixtures moved from `tcl-codegen/tests`. Normal dependencies: `tcl-codegen`, `tcl-compiler`, `tcl-native-plan`, `tcl-lowering`, `tcl-binding`, `tcl-model`, `tcl-ir`, `tcl-source`, `tcl-names`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-bytecode`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api`, `rustc-hash`; dev: `tcl-vm`. No feature edge, no `tcl-catalogue`.
- **`tcl-codegen`** keeps `codegen`, including `codegen::wasm::compile_wasm` (departure 1). It dropped `tcl-ir` and `rustc-hash` (unused after the move) and its dev-dependencies are `tcl-vm` alone: `tcl-compiler` with `test-support` and `tcl-test-support` went, and the `dev-feature tcl-codegen tcl-compiler` exception row with them.
- **Edges cut inside the old crate:** `inlining::reference::claim_for` became the emitter's private `reference_claim` (`codegen/emitter/mod.rs`); `codegen::native_substitution` calls `tcl_binding::command_binding::{native_entry_config, native_entry_options}` directly instead of the compile service's wrappers; `test_support::captured_native_entry_with_owner` no longer installs a `BytecodeCompileService` for its empty setup (the `_using`/`_with_request` variants had no other caller).
- **Façades removed:** `codegen::helpers` (seven emitter files and two `tcl-codegen-it` tests name `tcl_native_plan::codegen_helpers`) and `codegen::wasm`'s re-export of `SemanticOptimisationConfig`/`SemanticOptimisationPassId` (five files name `tcl_model::semantic_optimisation`).
- **Consumers:** `tcl-engine-tclvm`, `tcl-debugger`, `tcl-irule-test`, `tcl-vm-wasm` swap `tcl-codegen` for `tcl-compile`; `tcl-explorer`, `tcl-fuzz`, `tcl-codegen-it`, `tcl-vm-it`, `tcl-spectcl-it` name both; `tcl-vm-cli` names `tcl-compile`, with `tcl-codegen` a dev-dependency for its `eval` example. `tcl-cli` and `tcl-mcp` use `compile_wasm` and emitters only, so they depend on `tcl-codegen` alone. 142 Rust files changed `tcl_codegen::{compile_service, inlining}` to `tcl_compile::…`; `#[path]` includes of the moved fixtures follow.
- **Visibility.** Three declarations widened, each because `tcl-compile` calls it: `codegen::native_substitution` (module, `pub(crate)` to `pub`), `native_substitution::compile` and `emitter::module_manifest` (`pub(crate)` to `pub`, with doc comments). None for a test.
- **Ledgers and gates.** Workspace members; `crate-layers.tsv` (`tcl-compile` 5/2; `tcl-engine-tclvm` to rank 3 and `tcl-spec-hooks` to rank 4, which depend on it), `crate-roles.tsv`, `deny.toml` regenerated (`crate-layer --write`), `crate-layer-exceptions.tsv` (row removed). The layering owner lists (`LEGACY_PROTECTED`, `ANALYSIS`, `GRAMMAR_CONSUMERS`), `ANALYSIS_TIER_ROOTS`, the diagnostic-emission roots, `dialect-drift`'s document crates and the `command_table_transitions` owner list name `tcl-compile` beside `tcl-codegen`. `retired-api-gate` rejects `tcl_codegen::compile_service`, `tcl_codegen::inlining`, `codegen::wasm::SemanticOptimisation{Config,PassId}` and `codegen::helpers::` (one-line `anywhere(..)` needles; new test `driver_paths_cannot_return_to_the_emitters`). CI: the `rust-tests` path filter and the pages workflow (and its canonical copy under `bigip-report-gen`) watch `rust/tcl-compile`; `wasm-real-link` runs `-p tcl-compile`. The shard map gains `tcl-compile` (lib, shard 3) and `tcl-compile::wasm_real_link` (shard 5); the two heavy tests are re-keyed. The ownership ledgers (`memos`, `walkers`, `test-cleanup`, `parser-callers`, `parser-review/execution`, the two `split-tests-tcl-compile-292` inventories), `shared-utility-contracts-rust.md` (nine owner rows now name crate `tcl-compile`), `registry-axes.md` and its pin follow the files. `project-layout.md` has a `tcl-compile` row; `architecture.md`, the glossary and the compiler design pages name the new paths. Six host lockfiles gained the package (dependency-list edits only); `check-host-lockfiles` passes.

## Tests

- Moved with their code, unchanged: `tcl-compile` 20 unit tests (`compile_service`, `inlining`) and the 25 `wasm_real_link` tests. Item 499: nothing deleted. One fixture simplified (above); no assertion changed.
- Added: `retired_api_gate::tests::driver_paths_cannot_return_to_the_emitters`.
- Path-only rewrites in `tcl-codegen-it` (29 files), `tcl-vm-it` (93), `tcl-spectcl-it` (2) and the consumers' sources.

## Evidence

RESULTS

## Departures from the design

1. **`compile_wasm` and the WASM pipeline stay in `tcl-codegen`.** It builds no unit (the `UnitBuildOptions` sites the design cited were test code that has since moved). It selects a plan over a built `CompilationUnit`, which the WASM backend reads too. Moving it would widen `emit_wasm`, the emission modes, the native-add selectors and the semantic plan to `pub` for no dependency gain, and would make `tcl-cli` and `tcl-mcp` depend on the driver crate.
2. **Inlining builds no unit** (the design's open question): it is an IR-to-IR pass over `tcl_compiler::{expr_ast, expr_parser, var_escape}`. It moved to `tcl-compile` as decided, beside its one production caller.
3. **Step 5 partly.** `tcl-codegen`'s own tests compile without `tcl-compiler/test-support`, so the edge went without moving fixtures; `tcl-codegen-it` and `tcl-compiler-it` keep theirs (item 296).
4. **Step 3 (binding facts as annotated-command reads) is not done.** It waits for item 50; `tcl-codegen` still names `tcl_binding` in 48 files.

## Leftovers

FOLLOWUPS
