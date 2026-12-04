# Item 252: the `tcl-ir` crate

**[in progress]** Started 3 December 2026 from base `e3bdc0ba28` (`origin/work`, item 277 completed). The design is [step 6 of the compiler split](../../../../design/compiler/crate-split/06-tcl-ir.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md).

Done when (plan and design, *Verification*):

1. `rust/tcl-ir` builds, and `cargo tree -p tcl-ir` shows no `tcl-compiler`.
2. The module-layers ledger shows no reference from `tcl-ir` to a binding, lowering or analysis module; `rg 'command_binding::' rust/tcl-ir` finds nothing.
3. `bpf-tcl-ir` names no `tcl_compiler::ir` path.
4. No bytecode change (`bytecode-compare`) and identical `tcl explore --json` IR snapshots before and after.
5. The step's measurement record (item 90).

## Survey at base

### What moves (lines, with inline tests)

| Source in `tcl-compiler` | Lines | Binding-side names it holds or calls |
|---|---:|---|
| `ir.rs` | 146 | none (the test-support `native_call_for_test`) |
| `ir/command_tokens.rs` | 521 | fields `evaluated_body`, `source_binding`, `nested_bindings`, `variable_accesses`, `hosted_taint_context`; methods over them (`native_lexer_config`, `relocate_variable_proofs`, `restore_source_proofs`, `inherit_nested_bindings`, `variable_access_at`, …) |
| `ir/script.rs` | 569 | `Script`'s `implicit_math_invocations`, `expression_preparations`, `native_compilation_failure`, `native_compilation_admission`; `CommandBindingSite::variable_context` (`ResolveContext`); `evaluated_command_word` |
| `ir/module.rs` | 960 | `source_entry`, `retained_source_bindings`, `future_call_sites`, the four original-body maps, `procedure_implementation_bodies`; the `SourceCommandTarget` lookups; `original_source_formal_topology`; `environment_ingress::resolve_environment` |
| `ir/definitions.rs` | 298 | `Procedure::publication` (`SignatureSourceCommand`, already `Receipts::Command`); `MethodDef`'s receiver context and formal topology; `conditional_lattice_entry` (`connection_scope`, `var_resolve`) |
| `ir/definition_script.rs` | 298 | three `registry_invocation` calls; `ClassDef`; `SourceAnalysisEntry` |
| `ir/source_bpf_command.rs` | 641 | `RetainedSourceModuleBindings`; `lattice_rebase` calls |
| `ir/method_identity.rs` | 144 | the constructor from `SourceReceiverMethodEntry` |
| `ir/byte_source_namespace.rs` | 111 | `SourceAnalysisEntry` |
| `ir/statement.rs`, `synthetic_marker.rs`, `procedure_identity.rs` | 1,536 | none |
| `ir/tests.rs` | 920 | test module (39 tests) |
| `cfg.rs` | 1,258 | `Function`'s `metadata_context` (`cfg_builder`), math and preparation lists, `source_may_calls`, compilation failure and admission, three `DynamicNameBarrier`s |
| `lattice_rebase.rs`, IR half | ~300 of 483 | none (`rebase_function_unit` stays, ranked `tcl-unit`) |

`cfg_layout.rs` stays in the compiler: the ledger ranks it `tcl-lowering`, and the test partition places its tests there.

Inherent `impl` blocks of the IR types outside `ir/` and `cfg.rs`: `command_binding/allocation_relocation.rs` (`CommandTokens`), `command_binding/origin_inventory.rs` (`Module`), `variable_bindings.rs` (`Function`). They become binding-side extension traits.

### Consumers at base

Files naming `crate::ir`, `crate::cfg`, `tcl_compiler::ir` or `tcl_compiler::cfg`: `tcl-compiler` 583, `tcl-compiler-it` 180, `tcl-codegen` 60, `tcl-codegen-it` 22, `tcl-lsp-core` 30, `tcl-explorer` 13, `bpf-tcl-ir` 12, `tcl-lsp-core-it` 5, `f5-xc` 4, `tcl-lsp-db` 4, `tcl-lsp-db-it` 3, `tcl-diagram` 2, `tcl-spec-studio` 2, one each in `bpf-tcl-ir-it`, `tcl-cli`, `tcl-irules`, `tcl-lsp-server`, `tcl-spectcl`, `tcl-spectcl-it`, `tcl-vm-it` and `xtask`. Field reads through the five command annotations: about 1,400 (design table).

## Plan

`tcl-ir` is generic over `F: Facts`, `Facts: tcl_model::Receipts`. Departures from the design's sketch, decided by the survey:

- `Facts` has five slots, not three: `Command` (per `CommandTokens`), `Script` (per `Script`: the math, preparation, failure and admission records the design put only on `Function`), `Function`, `Module`, and `VariableContext` (the `ResolveContext` that `CommandBindingSite` and `IrulesEventBody` carry). `Procedure::publication` uses the existing `Receipts::Command`.
- The aliases live in `tcl_compiler::command_binding::{ir, cfg}`, binding's module, which step 8 moves to `tcl-binding`; `tcl_compiler::ir` and `tcl_compiler::cfg` are retired, so `bpf-tcl-ir` and every other consumer names binding's aliases (or `tcl_ir` for the non-generic types).
- The methods that read binding's facts become binding-side: methods on `InvocationBinding`, `ScriptFacts`, `FunctionFacts` and `ModuleFacts`, or extension traits over the aliases.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| L | The `tcl-compiler` lib tests that read the registry (separate commit) | done |
| P1 | `rust/tcl-ir`: `Facts`, the generic IR and CFG types, the IR half of `lattice_rebase`; binding's facts records and aliases; every consumer rewritten; old paths deleted | done |
| P2 | Ledgers and gates: `deny.toml` (`crate-layer --write`), `crate-roles.tsv`, layering owners, `module-layers.tsv`, `module-back-edges.tsv`, retired-api-gate needles, owner-resolution manifest, test-cleanup, project layout, host lockfiles | done |
| P3 | Tests (item 499): the moved inline tests against `tcl-ir`'s public API with a local test `Facts`, or recorded | recorded; item 565 |
| P4 | Close-out: bytecode and explorer comparison, clippy, `make xtask-gates`, the `-it` comparison, measurement record, design *As built*, plan | done |

## L: the `tcl-compiler` lib tests that read the registry

At base, `cargo test -p tcl-compiler --lib` passed 1,484 and failed 28. Each failing test was rerun alone: three panic with `NOT_INSTALLED`, and 25 fail at their own assertions because no surface set is installed (several only after another test's panic poisoned the registry cache in the full run).

- All 28 existed, unchanged, at item 264's close (`56418386e5`): `git log -S` over `56418386e5..e3bdc0ba28` finds none of their functions added or changed, so items 480, 275–277 and 558 did not introduce them.
- 26 are rows of the 264a survey's compiler baseline (`ownership/split-tests/compiler-baseline.tsv`, at `84e054b9df`): 23 failed with the old test-install fallback on as well as off (`other_fail`), and 264a's survey selected only tests that panicked `NOT_INSTALLED`, so it never moved them; three were `NOT_INSTALLED` rows of package P04 that stayed in `src`. Of the other two, `unavailable_overlay_is_retained_before_every_analysis_walk` passed alone with the fallback off and `missing_requirements_description_reports_the_unmet_stack_requirements` is not in that baseline.
- Fixed per item 499: eight tests that use only public items moved to `tcl-compiler-it` `it_5::unit_l499` (one file per source module; paths rewritten, `install_surfaces` added, the lowering tests' two rule constants copied); 20 that assert private items were deleted, with the test-only helpers and emptied files they leave. The plan's item-499 bullet lists every name and reason; item 564 tracks public coverage for the deleted ones and the five moved ones that still fail.
- Proof pages naming the moved tests point at the new paths; the lines naming deleted tests are removed.

After: `cargo test -p tcl-compiler --lib` passes 1,484 and fails none. `cargo test -p tcl-compiler-it --test it_5 -- unit_l499`: three pass (the three `NOT_INSTALLED` rows) and five fail, each failing with the fallback on in the 264a baseline too (`other_fail`).

## P1: the crate and its consumers

- `rust/tcl-ir` holds `ir/` and `cfg.rs` as they were, generic over `F: Facts`, plus `rebase` (the IR and CFG half of `lattice_rebase.rs`, with `rebase_function` for a CFG). `Facts` has the slots `Invocation`, `Script`, `Function`, `Module`, `Method` and `VariableContext`, and eight hook functions for the reads the generic code makes (the evaluated command word, the evaluated body's scripts, whether an invocation's source is derived, the invocation and module lexer configs, the module's invocation dialect, and whether a module retains an original body). Its dependencies are `tcl-core-types`, `tcl-dialect`, `tcl-expr`, `tcl-lexer`, `tcl-model`, `tcl-names`, `tcl-native-model`, `tcl-registry`, `tcl-runtime-api`, `tcl-source` and `tcl-syntax`; `cargo tree -p tcl-ir` shows no `tcl-compiler`, and `rg 'command_binding::' rust/tcl-ir` finds nothing.
- Binding's side is `tcl_compiler::command_binding::{ir, cfg, ir_facts}`: `ir` and `cfg` alias each generic type at `BindingReceipts` and re-export the rest; `ir_facts` has the records (`InvocationBinding`, `ScriptFacts`, `FunctionFacts`, `ModuleFacts`, `MethodFacts`), `impl tcl_ir::Facts for BindingReceipts`, and the extension traits that carry the methods which read them (`CommandTokensBinding`, `ModuleBinding`, `CommandBindingSiteBinding`, `IrulesEventBodyBinding`, `MethodInventoryBinding`). The five inherent `impl`s on IR types elsewhere in the compiler became traits too: `FunctionSourceTokens` (`variable_bindings`), `CommandTokensAllocationSites`, `ModuleInvocationSource`, `ModuleDefinitionScripts` (and the crate-private `ModuleDefinitionScriptRetention`), `ModuleByteSourceNamespace` and `SourceBpfModuleBinding`, re-exported from `command_binding`. `definition_script.rs` and `byte_source_namespace.rs` moved into `command_binding`, and the BPF module context into `command_binding/source_bpf.rs`.
- Consumers name the aliases. `crate::ir`, `crate::cfg`, the root re-export `tcl_compiler::{Module, Procedure, Script, Statement}`, `tcl_compiler::rebase_script` and `lattice_rebase`'s span helpers are gone; `lattice_rebase.rs` keeps `rebase_function_unit` only. A moved field is read through `.facts`, and three accessors keep the common reads short (`CommandTokensBinding::{source_binding, nested_bindings}`, `ModuleBinding::source_entry`).
- `tcl-codegen`, `bpf-tcl-ir` and `tcl-compiler-it` depend on `tcl-ir` directly for `tcl_ir::rebase`.
- Test files touched: 317 under `tests/` or an `-it` crate (258 in `tcl-compiler-it`, 29 in `tcl-codegen-it`). All are path rewrites (`tcl_compiler::{ir, cfg}` to `command_binding::{ir, cfg}`, a trait import, `.facts.` on a moved field, or a struct literal's five invocation fields folded into `facts`); none changes an assertion. The three inline test modules of `ir/` and `cfg.rs` moved unchanged to `command_binding/{ir_tests, cfg_tests, procedure_identity_tests}.rs` (P3).
- `cargo clippy --workspace --all-targets -D warnings` is clean; `cargo test -p tcl-compiler --lib` passes 1,484, as before.


## P2: ledgers and gates

- `deny.toml` regenerated with `cargo xtask crate-layer --write`. `crate-roles.tsv` has `tcl-ir	generic`; `crate-layers.tsv` puts `tcl-ir` at layer 4a, rank 4, and `tcl-compiler` at rank 5. The layering owners (`semantic_ownership/layering.rs`) list `tcl-ir`'s eleven allowed dependencies, and the source scans name it.
- `module-layers.tsv` drops the `cfg`, `ir` and `lattice_rebase` rows that moved; `lattice_rebase` stays as a `tcl-unit` row. `module-back-edges.tsv` drops the `ir`/`cfg` rows and records the counts the move changed (`analyser::types -> command_binding` 55, `command_binding -> connection_scope` 2, new `command_binding -> cfg_builder` 1 and `declared_frame_effects -> command_binding` 1).
- `walkers.tsv`, `memos.tsv`, `test-cleanup.tsv`, the registry-axes pin and the generated `registry-axes.md` and `value-transfers.md` name the new files.
- Owner resolution: the manifest's source paths and routes name `tcl-ir`'s files, `command_binding/ir_facts.rs` and the moved `definition_script.rs` and `byte_source_namespace.rs`; `Module::future_call_sites` is now `ModuleFacts::future_call_sites`, and the two `ModuleBinding` methods that were `pub(crate)` are `pub` with their trait. The source-internal route validator learned three things, each with a fixture test (`binding_aliases_route_through_facts_slots_accessors_and_extension_traits`): a binding alias of another crate's generic type (`type CommandTokens = tcl_ir::CommandTokens<BindingReceipts>`) resolves a field typed `F::Slot` through the crate's `impl tcl_ir::Facts for BindingReceipts`, and that facts slot adds no hop to a route; a zero-argument trait accessor whose body only projects fields (`self.facts.source_binding.as_ref()`) carries the route of those fields; and an extension trait declared beside its implementation, for a type the file neither declares nor gives inherent methods, declares owner methods with the trait's visibility. The existing route kinds (`parameter-field:tokens:source_binding` and so on) are unchanged.
- retired-api-gate needles: `tcl_compiler::ir::`, `tcl_compiler::cfg::`, `tcl_compiler::{ir`, `tcl_compiler::rebase_script` and the root re-export spelling. `crate::ir::` and `crate::cfg::` are not needles, because `tcl-ir` and `bpf-tcl-ir` own modules of those names.
- `project-layout.md` has a `tcl-ir` row; the live design docs and the name-resolution proof pages name the new paths. Handover and history files keep the old ones.
- The syntax-tree contract (`contracts/parsing.md`) names no IR file, so the design's "IR-statement range rule" needed no change.
- Host lockfiles: eight `Cargo.lock` files outside the root workspace gained the `tcl-ir` package (`cargo update --workspace --offline`; additions only).

## P3: tests

- No test changed crate. The inline test modules of the moved files stayed in `tcl-compiler`, moved unchanged beside binding's aliases with only their paths rewritten: `command_binding/ir_tests.rs` (36 tests, from `ir.rs`), `command_binding/cfg_tests.rs` (22, from `cfg.rs`) and `command_binding/procedure_identity_tests.rs` (2, from `ir/procedure_identity.rs`), and the one `source_bpf` test (`closed_bpf_effects_refuse_over_budget_scalar_tree`) moved with its code into `command_binding/source_bpf.rs`. That is 61 tests, path-only, matching the 61 literal declarations of `ownership/split-tests-tcl-ir-252-tests.tsv`. Each still names its subject through `command_binding::{ir, cfg}` at `BindingReceipts`; none reaches a private item of `tcl-ir`.
- `tcl-ir` has no tests of its own yet. The ledger's IR252-P1 rows (22 `cfg` and 2 `procedure_identity` tests that read no registry) are candidates for `tcl-ir` with a local test `Facts`; that rewrite is item 565, done on 3 December 2026: the 24 tests live in `rust/tcl-ir/tests/cfg_and_procedure_identity.rs` (local `Plain` `Facts`/`Receipts`, public API only, no new dependency), the compiler-side `cfg_tests.rs` and `procedure_identity_tests.rs` are deleted, and the ledger rows name the new homes. The compiler keeps 37 of the 61 (`ir_tests.rs` and the `source_bpf` test).
- Path-only rewrites of test files: 317 under `tests/` or an `-it` crate (P1), plus the four files above.

## P4: close-out evidence

- Done when (design 06): `tcl-ir` builds and `cargo tree -p tcl-ir` shows no `tcl-compiler`; `rg 'command_binding::' rust/tcl-ir` finds nothing; `tcl-ir` names no binding, lowering or analysis module (`module-layers.tsv` has no `tcl-ir` row); `bpf-tcl-ir` names no `tcl_compiler::ir` path (`retired-api-gate` rejects it).
- Bytecode and explorer, the `tcl` CLI built at P1's parent (`7f36375a77`) and at P1 (`1534de16c1`), over 39 files (24 tcllib modules and Tcl 9.0's `library/*.tcl`): `tcl dis` at 8.4, 8.6, 9.0 and 9.1 is byte-identical for all 156 outputs. `tcl explore --json` is identical after ordering lists for 37 files; the other two (`uri.tcl`, `install.tcl`) also differ between two runs of the base binary, in the order of def-use lists, and a base run matches a P1 run.
- Workspace clippy `--all-targets -D warnings`: clean (after the merge of `origin/work` at `fe50444719`).
- `make xtask-gates`: 50 of 50. `check-host-lockfiles` and `check-name-resolution-proofs` pass.
- The `-it` suites (`RUST_MIN_STACK=67108864`, `TCL_LIBRARY` unset, `TCL_LSP_JIMSH` set), against the item-277 close-out runs: `tcl-codegen-it` 108, `tcl-vm-it` 59 and `tcl-lsp-core-it` 1,365 failures, identical sets. `tcl-compiler-it` 1,582 against 1,577: the five extra are the `it_5::unit_l499` tests that package L moved there, which failed before the move too (item 564); nothing else differs.
- Measurement: an edit to `rust/tcl-ir/src/statement.rs` rechecks 328 workspace targets (`cargo check --workspace`); 46 workspace crates depend on `tcl-ir`. The release-build latency, VM benchmark and binary-size measurements are CI-only and were not taken (as for items 248, 249, 276 and 280).
