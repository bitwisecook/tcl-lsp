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
| L | The `tcl-compiler` lib tests that read the registry (separate commit) | |
| P1 | `rust/tcl-ir`: `Facts`, the generic IR and CFG types, the IR half of `lattice_rebase`; binding's facts records and aliases; every consumer rewritten; old paths deleted | |
| P2 | Ledgers and gates: `deny.toml` (`crate-layer --write`), `crate-roles.tsv`, layering owners, `module-layers.tsv`, `module-back-edges.tsv`, retired-api-gate needles, owner-resolution manifest, test-cleanup, project layout, host lockfiles | |
| P3 | Tests (item 499): the moved inline tests against `tcl-ir`'s public API with a local test `Facts`, or recorded | |
| P4 | Close-out: bytecode and explorer comparison, clippy, `make xtask-gates`, the `-it` comparison, measurement record, design *As built*, plan | |
