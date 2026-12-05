# Item 117a: the rest of `tcl-native-model`

**[completed]** Status, 2 December 2026: `rg 'tcl_registry::native_' rust/tcl-vm runtime/rust` returns zero lines (535 at the start of the second part, 103 at the owner decision). `cargo tree -p tcl-native-model -e all` names neither `tcl-registry` nor `tcl-catalogue`. Both done-when checks hold.

The first part landed on 27 November 2026 (see the design's [as built](../../../../design/registry/registry-split/117-native-model.md#as-built-117a-first-part-27-november-2026)). This pass started from base `5d1d52f97e`. The ledger is [`native-model.tsv`](../../ownership/native-model.tsv); no row is `pending`. The third part is in the design's [as built](../../../../design/registry/registry-split/117-native-model.md#as-built-117a-third-part-2-december-2026).

## Done

| Package | What moved | Engine lines |
|---|---|---|
| P1 runtime leaves | `native_event` and `native_jim_exists` moved whole. `native_vwait`, `native_list_assignment` and `native_tcloo_bootstrap` split, and `DefinitionReceiver` moved down with the bootstrap. | 535 → 507 |
| P4a | `native_compiler_words` and `native_compiler_word_projection` moved whole, with `InvocationWord`, `InvocationWordKind`, `NativeCompilationWordShape` and `splits_into_text_tokens`. `native_package` moved whole. | 507 → 433 |
| P4b | `native_scripted_distribution` moved whole, with the Jim dictionary and ensemble bodies and `dictionary_scope`'s scripted wrappers. | 433 → 396 |
| P5 | `native_ensemble`'s and `native_command_literal`'s word selectors joined their protocol halves. `native_jim_info`, `native_tcloo_info`, `native_channel_options` and `native_exec_options` split. | 396 → 338 |
| P4c | `native_procedure` split. The engines now select the definition from the argument count. | 338 → 275 |
| P4d | `native_rmw` split. | 275 → 249 |
| P4e | `native_stock_list` and `native_dictionary`'s runtime half split. | 249 → 202 |
| P2/P3a | `native_compilation` split: the plain vocabulary, compiled-body traversal, expression compilation and `NativeCompilerImplementationLookup` moved down. Fourteen recipes moved whole: control, error, info exists, introspection, list index, list operations, mathop, namespace string, return, switch, unset, array, each and dict each. | 202 → 117 |
| P3b | `native_namespace_binding_compilation` and `native_namespace_upvar_compilation` moved whole. | 117 → 103 |
| P6 (`01a811a25c`) | The owner decision: `SemanticOperationId`, `IntrinsicId`, `Arity`/`ArityCount` and the typed hook IDs `LoweringHookId`, `CodegenHookId` and `InlineCodegenHookId` moved down, re-exported at their old paths. | 103 → 103 |
| P7 (`a954616c8f`) | `NativeCompilationSpec`, `Grammar`, `Selection` and `SuccessfulHandlerSpec` moved down, with `select` generic over the model's `NativeCompilationWords`. `NativeDictionaryCommand` moved. Dictionary, dictionary scope, string operand, string trim and TclOO compilation moved whole; scalar, string, string-is and instruction-plan split. | 103 → 103 |
| P8 (`7fb2b7e34b`) | Upvar, TclOO registration (with `ObjectDispatchLayer`), coroutine, control instructions, try, list replace, regexp and `native_expression_program` moved whole; the string range, insert, replace and map recipes joined their halves. `mathfunc`'s dispatch moved to `native_mathfunc`, and `authored_math_functions::provider` moved with the expression program. The engines plan instructions through `NativeInstructionPlanning`. | 103 → 0 |

Shapes used throughout:

- **Inherent methods.** An extension trait over `InvocationDialect` whose types moved becomes inherent methods in the model, and its engine imports are dropped.
- **Core re-exports.** A whole-moved module is re-exported by the core under its old path (`pub use tcl_native_model::native_x;`). A split module's core half starts with `pub use tcl_native_model::native_x::*;`. This keeps the surface crates and the compiler compiling unchanged; neither is edited.
- **Core extension traits.** Where a model type keeps a method that reads core types (`ArgRole`, `Arity`, `InvocationArguments`, `InvocationFacts`, the compile selection or the definer grammar), the method becomes a core extension trait: `NativeVwaitDialect`, `NativeClassFactoryGrammar`, `NativeProcedureDefinitionGrammar`, `NativeIncrementAmountEmbedding` or `NativeStockListCompletion`. Its users import the trait.
- **Crate-root spec readers.** The engines reach the spec readers that stay in the core through the crate root until item 291. This follows the `JimTryDialect` precedent; the list is under "What item 291 owes" below.
- **Generic inversion.** Where a moved type's method reads a core type through a trait the model can own, the model defines the trait and the core implements it (`NativeCompilationWords` for `InvocationWords`). Callers keep calling the inherent method.
- **Core traits in the prelude.** Every public core trait over a model type is re-exported at the crate root and in `tcl_registry::prelude`, so the surface crates' `use tcl_registry::prelude::*` needs no edit.
- **Fixtures.** Shared fixtures stay in `rust/tcl-registry/tests/data`. Moved unit tests include them by relative path, as the engines already do.

## Owner decision (2 December 2026)

The second part ended on an open choice: `NativeCompilationSpec`, `Grammar` and `Selection` name `SemanticOperationId` and `Arity`, so they could not move while those stayed in the core. The owner chose option 1 on 2 December 2026: `SemanticOperationId`, `IntrinsicId`, `Arity` and the typed hook IDs `LoweringHookId`, `CodegenHookId` and `InlineCodegenHookId` move into `tcl-native-model`, and the registry re-exports each at its old path. `AGENTS.md`'s registry rule names the new owner and the re-export. `ArityWindow`, `AnalyserHookId` and `ReturnTypeHookId` stay in the core.

## What item 291 owes

The engines name no `tcl_registry::native_*` path, but they still reach these core spec readers through the crate root (`tcl_registry::X`):

- instruction planning: `NativeInstructionPlan`, `NativeInstructionPlanning` (`spec.instruction_plan(...)`) and `original_dictionary_preparations`;
- the selected worker: `compile_original_selected_worker_path` and `OriginalSelectedWorkerCompilation`/`Invocation`/`PathCompilation`;
- the selection traits over model types: `NativeCompiledBodySelection`, `NativeCompilerNameEffectSelection`, `NativeSuccessfulHandlerSelection`, `NativeWordSelection`, `NativeOperandSelection`, `NativeDictionarySelection` and `NativeScalarCompiledConstant`;
- from the second part: `JimInfoDialect`, `NativeJimInfoProtocol`/`Dispatch`/`Report`, `info_oo_subcommands`, `resolve_fconfigure_option`, `resolve_exec_switch`, `NativeProcedureDefinitionGrammar`, `select_procedure_header` and `JimTryDialect`.

Each reads an installed spec, the core's word view or `value_transfer`. Item 291, which removes the engines' edge to the core, owes a way to hand the engines these answers (a resolved plan or selection passed in) without naming the core.

## Checks at the end of this pass (head `7fb2b7e34b` plus the close-out commit)

- `cargo fmt --check`: clean for the workspace and for `runtime/rust`.
- `cargo check --all-targets`: clean for the workspace and for `runtime/rust`.
- Workspace clippy (`-D warnings`, `--keep-going`): clean in every crate this pass touched. The `tcl-lsp-server` `too_many_lines` warnings (101/100) now carry reasoned allows, as the crate's other long handlers do, and the `param_traits_resolved_heads.rs` lints are fixed. Seven sites of the new `assert_is_empty` lint remain, in test files this work did not touch: `tcl-compiler-it`'s `it_2/unit_p13/alias.rs` (2) and `tcl-lsp-server-it`'s `commands_public.rs`, `preview_tickets_e2e/lenses_and_lifecycle.rs`, `readonly_reports.rs` (2) and `workspace_diagnostics_source_public.rs`.
- `make xtask-gates`: 41 of 50 pass, the same nine failures as at base, with no new finding. The moved `intrinsic` memo row now names the model's file, and `release-tables.tsv` pins the moved TclOO `DEFINITIONS` table. `cargo xtask crate-layer`: OK (7 protected crates).
- `cargo test -p tcl-vm-it --no-fail-fast` (4 threads, `TCL_LIBRARY` unset): the same 56 tests fail at base and at head.
- Unit tests: `tcl-native-model` 258 pass, and `tcl-registry --lib` 696 pass, 954 together, as at the start of the part. No test was deleted.

## Next steps

1. After item 264 lands, repoint the surface crates and the compiler to `tcl_native_model` paths, and drop the core's module re-exports.
2. Item 291: the crate-root spec readers listed above.
3. 117b, after item 255.

## Coordination

Item 264's close-out (P13) removes `rust/tcl-registry/src/commands/` underneath this work. No module moved here was entangled with `commands/`. No surface crate, `tcl-catalogue` or install-path file was edited. `tcl-compiler`, `tcl-codegen`, `tcl-registry-it` and `runtime/rust` only gained trait imports and repointed paths.
