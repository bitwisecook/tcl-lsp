# Item 280: the `tcl-values` crate

**[completed]** 3 December 2026. Started 3 December 2026 from base `6c950e95a9` (`origin/work`, item 265 completed). The design is [step 4 of the compiler split](../../../../design/compiler/crate-split/04-tcl-values.md); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md).

Done when (design, *Verification*):

1. `tcl-values` builds, and `cargo tree -p tcl-values` shows no `tcl-compiler`.
2. The module-layers ledger reports no binding module naming `tcl_expr_eval` or `analyses` (step 1's row for step 4).
3. The rows in `constants/execution.tsv` and `lists-dicts-arrays/folds/` give the same results before and after the move.
4. The SCCP, `tcl_expr_eval` and value-transfer test suites pass, compared by test name.

## Survey at base

### What moves (production lines)

| Source in `tcl-compiler` | Lines | Edges inside the compiler |
|---|---:|---|
| `analyses.rs`, lattice part (`LatticeValue`, `ConstValue`, `LatticeKind`, `LatticeText`, `MAX_CONSTSET_SIZE`) | ~200 of 301 | none |
| `tcl_expr_eval.rs` | 828 | `analyses::ConstValue`; evidence `native_numeric::{SourceNativeNumericObject, SourceIntegerContentsReads}` |
| `tcl_expr_eval/fold_ops.rs` | 945 | `native_numeric::SourceIntegerContentsRead`; `native_lowering::cells::variable_reference_place` |
| `tcl_expr_eval/services.rs` | 680 | `value_transfer::lattice_inputs::variable_name` |
| `fold_policy.rs`, `arithmetic.rs`, `numerals.rs`, `native_constant.rs` | 1,266 | none |
| `native_lowering::cells::{CellPlace, VariableWordDecline, variable_reference_place}` | ~70 | none (the module-layers ledger already ranks these rows `tcl-values`) |
| `value_transfer::lattice_inputs::variable_name` | ~20 | none |

`ir::SourceSite` and `place::CellIdentity`, named by the evidence, are already in `tcl-source` and `tcl-names`. `InvocationDialect` is in `tcl-native-model`.

### What stays

- `tcl_expr_eval/condition_facts.rs` (649): it reads `var_resolve`, `existence_query`, `registry_invocation`, `ir_helpers` and `sccp`. It leaves the `tcl_expr_eval` module (which ceases to exist) for a top-level compiler module `condition_facts`, an analysis client of the kernel. It uses the kernel's private `classify_operand`, `FoldValue` and `split_tcl_list`; the kernel exposes a literal classifier and the list split instead.
- `native_numeric` (binding level): its two evidence types reach the kernel only through type parameters.

### The evidence parameter

The kernel never inspects the evidence. It reads, from a proof, only the dialect, the numeric value and the existing string, and from an integer-contents receipt only the number, the contents and an acceptance check. So:

- `NativeOperandObjectIdentity<P>`, `RetainedNativeOperandProof<P>` and `NativeOperandProofs<P>` carry the source producer `P` untouched (the compiler supplies `Arc<SourceNativeNumericObject>`).
- An integer-contents receipt is any `R: IntegerContentsReceipt` (`number`, `contents`, `accepts_number`), which `native_numeric::SourceIntegerContentsRead` implements.
- The generic entry points erase both to the kernel's own projections before the walk, so the walk is compiled once (no per-client monomorphisation of the evaluator).

### Consumers at base

`tcl_expr_eval` is named in 58 compiler files, 3 `tcl-codegen`, 26 `tcl-compiler-it`, 1 `tcl-codegen-it` (plus comments in `tcl-numeric`, `tcl-lsp-server`, `tcl-vm-it`); `analyses::` in 66 compiler files and 29 elsewhere (`tcl-codegen`, `-it` crates, `tcl-explorer`, `tcl-irules`, `tcl-lsp-core`). Gates naming the paths: `owner_resolution/interpreter_consumers.rs`, `registry_axes.rs`, `grammar-bypasses.tsv`, `test-cleanup.tsv`, `module-layers.tsv`, `module-back-edges.tsv`, `retired_api_gate.rs`, `semantic_ownership/{layering,source}.rs`, `crate-roles.tsv`, `deny.toml`.

### Tests that move

`tcl_expr_eval/tests.rs` (88 tests), `double_string_policy_tests.rs` (2) and `reached_math_binding_tests.rs` (8). All but three use the public evaluator only. `original_boolean_value_advice_cannot_attest_a_retained_native_truth_stage` drives `make_fold_ops` and `FoldValue` directly (item 499: rewrite against the public analysis API or delete with a record); `an_ordered_comparison_states_the_half_line_on_each_edge` tests `condition_facts` and stays with it in the compiler; `split_tcl_list_handles_braces_and_quotes` tests a function that becomes public.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | Create `rust/tcl-values`; move the lattice, the kernel, the two lexical helpers; evidence as type parameters; `condition_facts` to its own compiler module; rewrite every consumer; delete the `lib.rs` re-exports; tests moved, the internal one rewritten or recorded under 499 | done (`d016af9b70`) |
| P2 | Ledgers and gates: crate roles, `deny.toml`, `crate-layer`, module-layers and back-edge ledgers, owner-resolution, retired-api-gate entries for the old paths, registry-axes paths, grammar-bypass and test-cleanup ledgers, contracts and project layout | done |
| P3 | Close-out: workspace clippy, `make xtask-gates`, the `-it` comparisons (`tcl-compiler-it`, `tcl-codegen-it`, `tcl-vm-it`) against base, the constants conformance rows, design and plan state | done |

## Not in this item

- `AbstractValue` over byte-exact `ExactValue`, `ValueEnv`, `Evaluation<E>` and `evaluate` (design decision 3: after Now 5, with SCCP conformance rows), and binding's `formal_value.rs` / `evaluated_word.rs` as clients of it. They need `AbstractValue`.
- The release-build latency, VM-benchmark and binary-size measurements.

## Item 499 record

The moved tests, the two rewritten ones (`original_boolean_value_advice_cannot_attest_a_retained_native_truth_stage` through the public analysis and evaluation entry points; `saturating_f64_to_i64_in_range_and_saturates` as `an_integral_double_result_converts_exactly_and_saturates`), the dropped `ExpressionApiResult` assertion, the ordering test kept beside `condition_facts`, and the two deleted field-readback tests in `analyses.rs` are recorded under item 499 in the plan.

## Close-out evidence

- Done-when 1: `cargo tree -p tcl-values` names no `tcl-compiler`; `crate-layer` passes with the `generic` row.
- Done-when 2: no `module-layers.tsv` row ranked at binding or below names `tcl_expr_eval` or `analyses`; `module-layers` reports `tcl-values` with no back-edges.
- Done-when 3: `cargo xtask conformance -- row::constants/` and `-- row::lists-dicts-arrays/folds/` give the same per-row output at base `6c950e95a9` and at HEAD (10 and 3 rows differ from their committed snapshots on the `rt` and `vm` engines at both).
- Done-when 4: failure sets by test name equal base: `tcl-compiler-it` 1,577 (159 SCCP / `tcl_expr_eval` / value-transfer), `tcl-codegen-it` 108, `tcl-vm-it` 59. `tcl-values` unit tests: 99 pass.
- Workspace clippy `--all-targets -D warnings` clean; `make xtask-gates` 48 of 50 (`registry-axes`: `interval_bounds.rs`, item 558; `file-sizes`: `tcl-cmd-core/src/clock.rs`; both at base).
