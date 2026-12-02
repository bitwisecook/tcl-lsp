# Item 117a: the rest of `tcl-native-model`

**[in progress]** Status, 2 December 2026: `rg 'tcl_registry::native_' rust/tcl-vm runtime/rust` is down from 535 matching lines to 103. `cargo tree -p tcl-native-model -e all` names neither `tcl-registry` nor `tcl-catalogue`. The first done-when check does not hold yet.

The first part landed on 27 November 2026 (see the design's [as built](../../../../design/registry/registry-split/117-native-model.md#as-built-117a-first-part-27-november-2026)). This pass started from base `5d1d52f97e`. The ledger is [`native-model.tsv`](../../ownership/native-model.tsv); 29 rows are still `pending`.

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

Shapes used throughout:

- **Inherent methods.** An extension trait over `InvocationDialect` whose types moved becomes inherent methods in the model, and its engine imports are dropped.
- **Core re-exports.** A whole-moved module is re-exported by the core under its old path (`pub use tcl_native_model::native_x;`). A split module's core half starts with `pub use tcl_native_model::native_x::*;`. This keeps the surface crates and the compiler compiling unchanged; neither is edited.
- **Core extension traits.** Where a model type keeps a method that reads core types (`ArgRole`, `Arity`, `InvocationArguments`, `InvocationFacts`, the compile selection or the definer grammar), the method becomes a core extension trait: `NativeVwaitDialect`, `NativeClassFactoryGrammar`, `NativeProcedureDefinitionGrammar`, `NativeIncrementAmountEmbedding` or `NativeStockListCompletion`. Its users import the trait.
- **Crate-root spec readers.** The engines reach the spec readers that stay in the core through the crate root until item 291. These are `JimInfoDialect`, `NativeJimInfoProtocol`/`Dispatch`/`Report`, `info_oo_subcommands`, `resolve_fconfigure_option`, `resolve_exec_switch`, `NativeProcedureDefinitionGrammar`, `select_procedure_header`, and `NativeCompilationSpec`/`Grammar`/`Selection`. This follows the `JimTryDialect` precedent.
- **Fixtures.** Shared fixtures stay in `rust/tcl-registry/tests/data`. Moved unit tests include them by relative path, as the engines already do.

## What is left (103 lines)

| Module | Lines | What blocks it |
|---|---|---|
| `native_expression_program` | 35 | `mathfunc::NativeMathFunctionDispatch`/`native_function_dispatch`, `authored_math_functions::provider` and `NativeCompilationGrammar` |
| `native_tcloo_compilation` | 14 | `NativeCompilationSelection`, `SemanticOperationId` and `native_instruction_plan` |
| `native_string_compilation`, `native_scalar_compilation` and the string recipes | 22 | `NativeCompilationSelection`/`Spec`, `SemanticOperationId`, `value_transfer::RepresentationEvidence` and `CommandRegistry` (tests) |
| `native_instruction_plan` | 10 | `NativeCompilationGrammar`/`Spec`, `substitution` and `InvocationWords` |
| `native_dictionary_compilation`, `native_dictionary_scope_compilation` | 11 | `NativeDictionaryCommand`, which is in the core because `NativeCompilationGrammar` names it, and `native_instruction_plan` |
| `native_control_instructions`, `native_try_compilation` | 5 | `native_control_instruction` dispatches on `NativeCompilationGrammar`; try needs control instructions |
| `native_coroutine_compilation`, `native_upvar_compilation`, `native_selected_worker`, `native_tcloo_registration` | 9 | `NativeCompilationSelection`/`Spec`/`Grammar`, `CommandRegistry`, `ObjectDispatchLayer` |

### Decision needed: `SemanticOperationId` and `Arity`

The blocker in every row above is the same. `NativeCompilationSpec` (`operation: SemanticOperationId`), `NativeCompilationSelection` (`Inline { operation, .. }`) and `NativeCompilationGrammar` (`Arity` fields, the recipe enums) name core vocabulary. The design moves these three types down ("they are data"), but it does not say where their field types go. There are two options:

1. **Move the field types down.** `SemanticOperationId`, `IntrinsicId`, `LoweringHookId`, `CodegenHookId`, `InlineCodegenHookId` and `Arity`/`ArityCount` would move into `tcl-native-model`. The core would re-export each at its current path. `IntrinsicId` is 1,184 lines over `tcl-runtime-api` guards. `ArityWindow` stays in the core because it names `Lifecycle`. After this move, the three compile types and every remaining recipe can move down.
2. **Leave the compile types in the core.** The engines would reach them through the crate root until item 291. Then the first done-when check needs the remaining recipe modules split, so that each one's selection reader stays in the core and is reached from the root.

Option 1 is the design's intent. It also moves registry-core vocabulary (the typed hook IDs) below the core, which `AGENTS.md`'s registry rule names as core. That is why it is left to the owner.

## Checks at the end of this pass (head `96086ab8a0`)

- `cargo fmt --check`: clean for the workspace and for `runtime/rust`.
- `cargo check --all-targets`: clean for the workspace and for `runtime/rust`. libtommath is at `tmp/tcl9.0.4/libtommath`, the fetched tree that `runtime/rust/build.rs` falls back to, so the runtime builds with bignums.
- Workspace clippy (`-D warnings`): clean in every crate this pass touched. It fails in `tcl-lsp-server` (three `too_many_lines`, 101/100) and in `tcl-compiler-it`'s `it_4/unit_p03/param_traits_resolved_heads.rs`. This pass touched neither file; the latter was last changed by `5379e2ee47`.
- `make xtask-gates`: 41 of 50 pass. The nine failures are:
  - `owner-resolution`: 27 problems, against 32 at base, all of them in item 264's removed `commands/` paths;
  - `kcs-index-links`, `grammar-bypass`, `catalogue-callers`, `value-transfers`, `semantics-matrix` and `evaluation-contexts`: item 264's surface moves (`commands/` links and paths, P13 tests, iApps/iRules counts);
  - `memo-type`: item 264's `commands/` rows. Its one finding in this pass's area, `native_jim_info`'s `TABLE`, was already unlisted at base and now has a `memos.tsv` row;
  - `registry-axes`: predates this work.
- `cargo test -p tcl-vm-it --no-fail-fast` (4 threads, `TCL_LIBRARY` unset): the same 56 tests fail at base `5d1d52f97e` and at head. None fails only at head.
- Unit tests: `tcl-native-model` 181 pass, and `tcl-registry --lib` 780 pass. No test was deleted. The tests that read core types stayed in the core (`native_compilation/compiler_words_tests.rs` and the core halves of `native_procedure`, `native_vwait` and `native_list_assignment`).

## Next steps

1. Get the owner's answer on `SemanticOperationId` and `Arity` (above).
2. Under option 1, move those types, then `native_compilation`'s three compile types. After that, `native_instruction_plan`, the string and scalar recipes, the dictionary compile recipes with `NativeDictionaryCommand`, control instructions, try, coroutine, upvar, TclOO compilation and `native_selected_worker` can move or split.
3. `native_expression_program`: move `mathfunc`'s `NativeMathFunctionDispatch` and `native_function_dispatch` down if they are pure dialect selection. `authored_math_functions::provider` stays in the core.
4. After item 264 lands, repoint the surface crates and the compiler to `tcl_native_model` paths, and drop the core's module re-exports.
5. Do work-list steps 6 and 7: the remaining manifest rows, the `xtask` paths, and `project-layout.md` rule 3.

## Coordination

Item 264's close-out (P13) removes `rust/tcl-registry/src/commands/` underneath this work. No module moved here was entangled with `commands/`. No surface crate, `tcl-catalogue` or install-path file was edited. `tcl-compiler` and `tcl-registry-it` only gained trait imports.
