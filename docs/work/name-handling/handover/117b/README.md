# Item 117b: the evaluation move

**[completed]** Status, 4 December 2026: the value-transfer driver's items (`evaluate_lifted`, `finite_inputs`, `validate_outcome`, `LiftedAnswer`, `PinnedInputs`) are defined only in `rust/tcl-analysis/src/value_transfer/lift.rs`. The per-command `CommandSemantics` implementations and statics are in the surface crates. The trait, its vocabulary and `resolved_invocation` stay in the registry core. `project-layout.md` rule 4 and the shared-utility manifest both name `tcl_analysis::value_transfer` as the driver owner, and `cargo xtask crate-layer` checks the definitions and both documents.

The pass started from base `9f81c49292`. The ledger is [`native-model-117b.tsv`](../../ownership/native-model-117b.tsv). Every row is at its destination. One row is deferred (`path`, below). The design's [as built](../../../../design/registry/registry-split/117-native-model.md#as-built-117b-4-december-2026) section records the decisions.

## Done

| Commit | What moved |
|---|---|
| `4f8a349f63` | `value_transfer/lift.rs` and `validate_outcome` (from `answers.rs`) moved from `tcl-registry` to `tcl-analysis::value_transfer`. `tcl-registry-it` and `tcl-spectcl-it` gained a `tcl-analysis` dev-dependency for the tests that drive a lift. |
| `69a42e0b91` | A new `tcl_dialect_tcl::value_transfer` module took `body`, `template`, `keyed_update`, `list_update`, `destructure`, `regex` and `selection` whole. From `builtins` it took the string range, length, first and match semantics, `EXPR`, the file stat, tempfile, gets, array default, vwait and trace may-write statics, the grapheme cursor and `ForeachLine`. It also took the completion statics (`error`, `break`, `continue`, `return`, `catch`, `try`), the `FOR`/`FOREACH`/`LMAP`/`WHILE` statics, `GLOBAL`/`VARIABLE`/`MY_VARIABLE` and `info default`, `ARRAY_UNSET` and `CONST_WRITE`. `TK_OPTION_MENU` moved to `tcl-lib-tk`, `THREAD_RESULT` to `tcl-lib-thread` and `SHAREDVAR` to `tcl-lib-irules`. |
| `32083d5e07` | `reference_body::derive` takes a `CommandLookup` from its caller. The SpecTcl loader passes the default registry. The crate-layer gate gained the driver check. Retired-API needles cover the moved paths, and the manifest rows and docs name the new files. |

The core kept what a surface or the core calls. Its new public items are:

- the `publication` module and its items, now `pub` because the moved writing routes call them;
- `ConstValue::as_bytes`, `ConstOps::logical_append`, `builtins::run_core`, `CellWriteSemantics::type_of` and `patterns::resolve_available_option_prefix_with`;
- the new constructors `IterationSemantics::{over_lists, counted, conditional}`;
- the new `completion::decode_return_in_context`, which the moved `return` semantics call;
- `reference_body::CommandLookup`.

Each became public because a moved production module calls it. No item became public for a test.

## Departures

1. *`path` stays in the core.* `tcl-compiler`'s `auto_path_eval/source_expression.rs` names `FILE_JOIN` and `FILE_DIRNAME` directly. A generic crate may not depend on `tcl-dialect-tcl`, so these statics wait until the compiler reads them through the spec (follow-up item 641).
2. *The pack-available direct evaluators stay in the core.* `LIST_OF_ARGS`, `LIST_LENGTH`, `SPLIT`, `FORMAT_TEMPLATE` and `BINARY_FORMAT` stay because the core's `pack_direct_evaluator` and `native_format_compilation` name them. `ExpressionRoute` and `BPF_EXPR` stay because `tcl-analysis` builds the expression route by language.
3. *Shared semantics types stay in the core.* `ScopeAliasSemantics` and `Base32Semantics` stay because statics in more than one surface crate are built from them. Only the statics moved.
4. *`reference_body`'s lookup is the default registry.* The pack loader has no `SurfaceSet` in hand, so `tcl-spectcl`'s loader and `tcl-registry-it`'s reference-body test pass `&|name| tcl_registry::default_registry().get(name)`. The lookup is now a parameter, so threading the loader's surfaces through is a caller change (follow-up item 642).
5. *`resolved_invocation` did not move.* Every module in it resolves a call against its spec, which is lookup. The analysis over resolved invocations moved with item 255.

## Tests

- Moved, with their modules, from `tcl-registry`'s unit tests to `tcl-dialect-tcl`'s: the inline tests of `regex` (2), `selection` (2) and `template` (1), and `return_value_transfer_keeps_actual_numeric_context_and_merged_error_code` (to the dialect's `value_transfer::completion`).
- Split: the registry unit test of audited cell and string relations kept its cell half, renamed `audited_cell_relations_keep_source_value_and_arity_distinct`. The string half became `audited_string_result_relations_keep_source_value_and_arity_distinct` in `tcl-registry-it` (`it_4/value_transfers/value_routes.rs`). It drives the moved statics through the public `TestInputs`.
- Deleted: the `#[cfg(test)]` helper `LiteralInputs::with_dynamic`, whose only user was the split string half.
- No other test changed. `tcl-registry-it`'s `the_binders_state_their_scope_alias_plan` builds its own connection-scope value instead of naming the moved `SHAREDVAR`.

## Checks at the end of this pass

- `make xtask-gates`: 49 of 50. `owner-resolution` fails on `rust/tcl-compiler/src/analyser/diagnostics/var_command/method_resolution.rs` (a hand-split qualified name from `67fefb3b56`, #2603/#2605, merged from `work`, and tracked as item 639). Nothing in this pass touches it. `cargo xtask crate-layer`: OK (360 crates). `cargo xtask retired-api-gate`: OK. `cargo xtask module-layers`: OK.
- `cargo clippy --workspace --all-targets --keep-going -- -D warnings`: every crate this pass touches is clean. Three findings remain, all in files merged from `work`: `tcl-lsp-session/src/provider_sources.rs:144` (an implicit hasher) and `tcl-compiler-it`'s `it_2/unit_p01/var_command/self_dispatch.rs:500, 512` (`assert!` on emptiness).
- `tcl-registry-it`, `tcl-spectcl` and `tcl-spectcl-it` at head and at the merged base `bf6e6ba6e2`: 41 failures at head, all among the base's 45. None is new.
- Unit tests: `tcl-analysis` 216 pass, `tcl-registry` 690 pass. `tcl-dialect-tcl` has 248 passing and 1 failing: `string_::tests::string_value_folds_match_tcl`, which fails at base too, on code this pass does not touch.
- `-it` suites (4 threads, `TCL_LIBRARY` unset) at `675f515365`, compared by failing-test name with item 255's results: `tcl-compiler-it` 1,579, `tcl-codegen-it` 111 and `tcl-vm-it` 42 failures, the same tests as item 255's. `tcl-lsp-it` and `tcl-lsp-server-it` could not build: `tcl-lsp-documents` (`reads.rs:58`, a `Send`/`Sync` bound on `DocumentState<D>`) fails on `work` from the concurrent session split, in files this pass does not touch.
- Bytecode: `tcl dis` from the `tcl` CLI built at `675f515365`, on item 253's 39 files for 8.4, 8.6, 9.0 and 9.1, against item 255's head outputs: 156 of 156 outputs identical.

## Next steps

1. Item 641: move `PathSemantics` and its statics to `tcl-dialect-tcl` once `tcl-compiler`'s `auto_path_eval` reads `file join`/`file dirname` through the spec.
2. Item 642: pass the loader's `SurfaceSet` lookup to `reference_body::derive` instead of the default registry.
