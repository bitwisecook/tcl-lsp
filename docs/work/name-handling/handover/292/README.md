# Item 292: `tcl-codegen` splits into emitters and `tcl-compile`

**[completed]** The emitter and driver split landed on 4 December 2026. The emitter dependency cut and final verification are part of the 6 December follow-up. Started from `de3d6b298e` (`origin/work`). The design is [292-codegen.md](../../../../design/build-time/292-codegen.md); the owner decision of 26 November 2026 split `tcl-codegen` in two. Item 256 (`tcl-native-plan`) ran at the same time in another session; its wip had landed on `work` by this item's first merge, so the native-plan paths below are its.

The [item 659 handover](../659/README.md) records the current dependency and
rebuild checks after the unit and diagnostics extractions.

The normal dependency tree excludes `tcl-unit`, `tcl-diagnostics` and
`tcl-optimiser`. The WASM planner and emitter consume retained facts through
`tcl-analysis`. The native planner uses the same interface to retrieve
registry-aware escape facts and validate body and metadata identity.
`tcl-unit` implements both interfaces using its existing queries, and
`tcl-codegen` uses it only as a dev-dependency to build real test inputs.
Emitter-only consumers name `tcl-codegen` for their emitter calls. All
three plan checks pass. The five integration suites ran on the item 291
merge. On the item 292 verification tree, `make rust-check` passed.
The workspace-wide smoke build in `make prep-pr` exhausted the cloud
worktree's disk. All 31 smoke tests passed in 15 individual harnesses.

## Follow-up verification

- `cargo tree --locked -p tcl-codegen -e normal` excludes `tcl-unit`,
  `tcl-diagnostics` and `tcl-optimiser`. The emitter's feature-free
  dev-dependencies are `tcl-unit` and `tcl-vm`.
- At the item 292 checkpoint, the CLI and MCP each used the emitter without
  a direct driver edge. Item 294 moved live bytecode compilation into the
  CLI, which now uses `tcl-compile` directly. The explorer and MCP name
  only `tcl-codegen` for their emitter calls. The explorer's normal tree
  excludes `tcl-compile`. MCP still reaches the driver through its SpecTcl
  runtime and iRule test tools. The WASM entry consumes finished analysis
  through `tcl_analysis::emission`.
- `make xtask-gates` passed 50 of 50 on the updated tree. The crate-layer
  gate processed 366 crates and module-layer found zero back-edges. Host
  lockfiles resolve, and `cargo fmt --all --check` and `make format`
  passed. Strict workspace Clippy passed with warnings denied. These
  checks ran before the concurrent item 119 changes expanded the gate
  inventory.
- `make prep-pr` completed formatting, generation, lint, type-checking
  and installer checks. Its workspace-wide smoke build exhausted the
  32 GB disk, including on retry with an explicit host target. After
  clearing the failed build's artefacts, the nine integration harnesses
  from that target ran 24 smoke tests. Cargo ran seven more in the six
  library harnesses with those packages selected. All 31 passed.
- In `cargo test --locked -p tcl-diagnostics -p tcl-codegen -p tcl-compile
  --no-run`, the warm control took 0.348 s and compiled zero crates. Adding
  `const _: u32 = 1;` to
  `tcl-diagnostics/src/analyser/diagnostics/widget_command.rs` took 6.443 s
  and rebuilt only `tcl-diagnostics`. Neither the emitter nor the driver was
  rebuilt. The measurement used four Cargo jobs and the worktree's
  incremental test profile at optimisation level 1. The source edit was
  restored.
- All 156 `tcl dis` outputs matched the immediate pre-change tree
  (`a0ea71bb`) across Tcl 8.4, 8.6, 9.0 and 9.1. The older item 283 archive
  matched 155 outputs. Its documented Tcl 8.4 difference for Tcl 9.0.4's
  `library/readfile.tcl` was present on both sides.
- The reference toolchains report Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4,
  9.1.0 and Jim `0.84-15-g2f8e155`.

Item 294 reported a memo-type drift from the MCP explain-flow event cache
introduced in item 293. The tool now constructs the event registry per
request through `EventRegistry::build`, as the CLI does. Item 294 carries
the corrected item 291 handover link.

### Integration suites

Counts are failures. The tests ran on `e8a2f82d` with the pinned interpreters
above, two libtest threads, and Cargo's incremental cache disabled to fit
the target directory. The server harness package alone used optimisation
level 0, as in the earlier detached replay. Its dependencies and the other
four suites retained optimisation level 1.

| Suite | Item 283 | Measured |
|---|---:|---:|
| `tcl-compiler-it` | 1,577 | 1,576 |
| `tcl-codegen-it` | 111 | 111 |
| `tcl-vm-it` | 42 | 43 |
| `tcl-lsp-it` | 1,380 | 1,380 |
| `tcl-lsp-server-it` | 37 | 38 grouped, 36 reproducible |

The sorted compiler failures match the 1,576-failure baseline the owner
accepted for [item 285](../285/README.md#checks). Adding only
`phi_undef_memo::switch_empty_arm_stages_analyse_in_linear_time` matches
the item 283 digest. That timing test passed, and the rewrite oracles
passed for the available C Tcl releases and Jim. All 27 failures
in the two affected native planner contract groups are in the earlier
named failure inventories. The sorted LSP failures match the item 283
digest published in item 285. That replay also left `TCL_LSP_TCLVM` unset.

The VM count matches the earlier 43-failure replay in the
[item 258 handover](../258/README.md). The older count of 42 is still
unmatched. Both WASM coroutine cases passed. All 38 grouped server
failures ran alone. Two passed and 36 reproduced, with no timeouts.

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

- Done when, line 2: `tcl-cli` and `tcl-mcp` call only `compile_wasm` and the emitters and depend on `tcl-codegen` alone; `cargo tree -p tcl-codegen -e dev --depth 1` shows no `test-support` feature. Lines 1 and 3 do not pass: `cargo tree -p tcl-codegen -e normal` (109 crates) lists `tcl-compiler`, directly and through `tcl-native-plan`, and `tcl-diagnostics`/`tcl-optimiser` are not crates yet. Item 659 carries them.
- Rebuilds (`cargo test -p <crate> --no-run`, test profile, after a one-line edit): a `tcl-compile` edit compiles no `tcl-codegen` unit and `tcl-compile` alone (5–8 s); an emitter edit (`codegen/peephole.rs`) compiles `tcl-codegen` (14–16 s), then `tcl-compile`; an analyser edit (`analyser/bounds_checks.rs`) compiles `tcl-compiler`, `tcl-native-plan` and `tcl-codegen`, then `tcl-compile`. 25 workspace crates depend on `tcl-compile` and 26 on `tcl-codegen` (normal edges): most consumers reach both through `tcl-explorer`.
- `-it` suites (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), failures by test name against item 117b's runs: `tcl-codegen-it` 111 = 111 after one fix (below), `tcl-vm-it` 42 = 42, `tcl-compiler-it` 1,577 against 1,579 (no new failure; `core_analyses::flow_sensitive_narrowing::{an_undefined_right_operand_never_reaches_the_arm, and_pure_right_keeps_both_facts}` pass after the analyser fix merged from `work`, `03c4156a92`). The first `tcl-codegen-it` run had one new failure, `inliner_containment::no_production_source_calls_the_procedure_inliner`, which scans production sources for `inline_module(` and found the new gate test's fixture line; the fixture now spells a `use`, and the test passes. `tcl-compile`: 20 unit and 25 `wasm_real_link` tests pass; `tcl-codegen`: 90 pass.
- Bytecode: `tcl dis` from the `tcl` CLI at this item's HEAD against item 255's outputs, on the 39-file corpus for 8.4, 8.6, 9.0 and 9.1: 156 of 156 identical. WASM: no file under `codegen/wasm` changed in this item except the removed re-export; `wasm_real_link` (25) passes and `wasm_tiers` gives the same outcomes as item 117b's run (its `framing_budgets_match_the_committed_golden` fails at both). No byte-for-byte WASM comparison against a base binary was taken.
- Gates (`make xtask-gates`, merged tree): 48 of 50. The two failures are on `work` already: `owner-resolution` (`method_resolution.rs`, item 639) and `file-sizes` (`optimiser/elimination.rs`). On the way, `workflow-sync` caught the pages workflow's canonical copy (fixed), and `crate-layer` caught duplicate `tcl-native-plan` rows in `crate-layers.tsv` and `crate-roles.tsv` that had reached `work` (removed).
- `cargo clippy --workspace --all-targets -- -D warnings` (before the last merge): one finding, `must_use_candidate` on `var_escape/original_slots.rs:93`, from item 256's wip (the file has since moved to `tcl-native-plan`); with that lint allowed, clean, with no LSP findings. `cargo xtask module-layers` passes on the merged tree (it failed earlier only on item 256's in-progress rows).
- `cargo test -p xtask retired_api_gate`: 19 passed. `check-host-lockfiles` passes.

## Departures from the design

1. **`compile_wasm` and the WASM pipeline stay in `tcl-codegen`.** It builds no unit (the `UnitBuildOptions` sites the design cited were test code that has since moved). It selects a plan over a built `CompilationUnit`, which the WASM backend reads too. Moving it would widen `emit_wasm`, the emission modes, the native-add selectors and the semantic plan to `pub` for no dependency gain, and would make `tcl-cli` and `tcl-mcp` depend on the driver crate.
2. **Inlining builds no unit** (the design's open question): it is an IR-to-IR pass over `tcl_compiler::{expr_ast, expr_parser, var_escape}`. It moved to `tcl-compile` as decided, beside its one production caller.
3. **Step 5 partly.** `tcl-codegen`'s own tests compile without `tcl-compiler/test-support`, so the edge went without moving fixtures; `tcl-codegen-it` and `tcl-compiler-it` keep theirs (item 296).
4. **Step 3 (binding facts as annotated-command reads) is not done.** It waits for item 50; `tcl-codegen` still names `tcl_binding` in 48 files.

## Leftovers

- **Item 659:** the rest of "done when": `tcl-codegen`'s direct `tcl-compiler` reads (`compilation_unit`, `expr_ast`, `expr_parser`, `var_escape`), its path to the unit crate through `tcl-native-plan`, and step 3's binding reads (item 50), after items 257 and 258.
- Item 296: `tcl-codegen-it` and `tcl-compiler-it` still enable `tcl-compiler/test-support`.
- Stale commands outside this item: `samples/wasm/README.md`, `budgets.tsv` and `scripts/dev/run-resolution-oracles.sh` run `-p tcl-codegen` for tests that live in `tcl-codegen-it`.

## After the unit split

The dependency check after items 258 and 659 still finds `tcl-unit` directly
in the WASM emitter and through `tcl-native-plan`. The driver now includes
only the shared `wasm_link.rs` fixture in its integration test.
`tcl-diagnostics` is absent from both crates' selected test dependency trees.
The warm one-line analyser edit rebuilt neither crate, which passes line 3.
Line 1 remains open because of the two unit paths. See the
[item 659 follow-up](../659/README.md) for the measurement.
