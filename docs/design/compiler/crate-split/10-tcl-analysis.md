# Step 10: extract tcl-analysis, and item 117's evaluation half

Part of [splitting tcl-compiler](../crate-split-design.md). Plan item 255,
then the evaluation half of item 117 (moving `value_transfer` and
`resolved_invocation` evaluation out of the registry into this layer). Builds
on [step 9](09-tcl-lowering.md) (`tcl-lowering`) and on step 4
(`04-tcl-values.md`), which moved the value kernel down. Steps 11
([`tcl-native-plan`](11-tcl-native-plan.md)), 12
([diagnostics and optimiser](12-diagnostics-optimiser.md)) and 13
([the unit](13-unit-and-db.md)) build on it.

**State, 4 December 2026: built.** `rust/tcl-analysis` holds the
per-function passes and the executable IR (item 255); `tcl-compiler` depends
on it. Item 117's evaluation half has not started. See *As built* below.

## Problem

The overview puts every value and summary pass into one `tcl-analysis` crate
(~85k): SCCP, value transfer, the rest of `tcl_expr_eval`, type inference,
shimmer, intervals, GVN, interprocedural, escape, taint, static loops and
side effects. The ledger shows two tiers, separated by the compilation unit
(measured as in step 7, 26 November 2026).

**Per-function passes.** These compute the fields of a `FunctionUnit`
(`compilation_unit.rs:236`: `cfg`, `ssa`, `sccp: SccpResult`,
`types`, `taints`, `memory_ssa`, `semantic_facts: SemanticAnalysisBundle`, …).
They do not read a built unit:

| Module | Lines | Refs to `compilation_unit` |
|---|---|---|
| `sccp` | 9,571 | 0 |
| `value_transfer` | 10,358 | 14, of which 13 are in `queries/proven_values.rs` |
| `tcl_expr_eval` (after step 4) | ≤4,391 | 0 |
| `type_infer` | 2,870 | 3 (`type_infer.rs`) |
| `intervals`, `interval_bounds` | 931, 1,564 | 0 |
| `static_loops`, `side_effects` | 1,873, 1,286 | 0 |
| `value_shapes`, `dataflow_graph` | 280, 516 | 0 |

**Whole-unit passes.** These read built `FunctionUnit`s and `CompilationUnit`s:

| Module | Lines | Refs to `compilation_unit` |
|---|---|---|
| `taint` | 12,486 | 40 (8 files) |
| `interprocedural` | 11,485 | 17 (6) |
| `shimmer` | 6,844 | 9 (2) |
| `gvn` | 1,933 | 7–8 (1) |
| `taint_interproc` | 2,219 | 4 (4) |
| `var_escape` | 5,628 | 1 (1) |

In turn, `compilation_unit` names `sccp` 46 times, `interprocedural` 25,
`value_transfer` 23, `ssa` 20, `dispatch_proof` 12, `semantic_analysis` 4,
`taint` 3 and `type_infer` 2. It builds each function's record from the
per-function passes, then runs the whole-unit passes over the records. One
crate holding both tiers and the unit would hold a cycle through the unit.
Splitting the passes from the unit puts 95 references the wrong way.

The two tiers, with the unit's build between them:

```mermaid
flowchart LR
  subgraph grpAnalysis["tcl-analysis: per-function"]
    perFn["sccp, value_transfer, type_infer, intervals, static_loops, side_effects"]
    execIr["executable_ir, world_state_ssa, dispatch_proof, semantic_analysis"]
  end
  subgraph grpUnit["tcl-unit"]
    build["compilation_unit: builds each FunctionUnit"]
    wholeUnit["taint, taint_interproc, interprocedural, shimmer, gvn, var_escape"]
  end
  build -- "calls" --> perFn
  build -- "SemanticAnalysisBundle" --> execIr
  wholeUnit -- "reads built units" --> build
```

What each tier can see, on a two-procedure file. SCCP over `double` alone
cannot know `$x`; whether `$y` in `main` is 42 is a question about the call,
and only the whole-unit tier reads `double`'s record from inside `main`'s:

**Source:**

```tcl
proc double {x} { expr {$x * 2} }
proc main {} {
    set y [double 21]
    puts $y
}
main
```

**Bytecode (tclsh 9.1.0):**

```text
$ printf 'source two.tcl\nputs [::tcl::unsupported::disassemble proc main]\n' | tclsh9.1   # header dropped
  Command 1: "set y [double 21]..."
  Command 2: "double 21..."
    (0) push 0 	# "double"
    (5) push 1 	# "21"
    (10) invokeStk 2
    (15) storeScalar %v0 	# var "y"
    (20) pop
  Command 3: "puts $y..."
    (21) push 2 	# "puts"
    (26) loadScalar %v0 	# var "y"
    (31) invokeStk 2
    (36) done
```

**Bytecode (tcl dis):**

```text
$ ./target/debug/tcl dis --dialect tcl9.1 two.tcl   # ::main only, label lines dropped
ByteCode ::main, 9 instructions, 37 bytes, 3 literals, 1 variables
    (0) push 0
    (5) push 1	# "21"
    (10) invokeStk 2
    (15) storeScalar %v0	# var "y"
    (20) pop
    (21) push 2
    (26) loadScalar %v0
    (31) invokeStk 2	# puts
    (36) done
```

**Result:**

```text
$ tclsh8.4 two.tcl; tclsh9.1 two.tcl; ./target/debug/tclvm two.tcl
42
42
42
$ ./target/debug/tcl opt --dialect tcl9.1 two.tcl
proc double {x} { expr {$x * 2} }
proc main {} {
    set y 42
    puts $y
}
main


# -------------
# optimised: 1 rewrite(s)
# O103  Fold pure-proc call to '::double' to its constant return
```

Neither compiler folds the call: `main`'s bytecode still invokes `double`. The
optimiser's O103 does, because it reads `double`'s record from `main`'s.

**Executable IR is analysis, not codegen.** `compilation_unit` computes a
`SemanticAnalysisBundle` per function (`compilation_unit/function_build.rs:31`)
from `executable_ir` (5,198 lines), `world_state_ssa` (2,111),
`dispatch_proof` (2,467) and `semantic_analysis` (1,026). `gvn` reads
`executable_ir` and `dispatch_proof`. So these sit below the unit, not in
`tcl-native-plan` above it.

## Design

### The crate

`rust/tcl-analysis` holds the per-function tier and executable IR:

| Group | Modules |
|---|---|
| Values | `sccp`, `value_transfer` (without `queries`), the non-kernel `tcl_expr_eval`, `type_infer`, `intervals`, `interval_bounds`, `static_loops`, `side_effects`, `value_shapes`, `dataflow_graph` |
| Executable IR | `executable_ir`, `world_state_ssa`, `dispatch_proof`, `semantic_analysis`, `mixed_region_plan` (it and `semantic_analysis` name each other once each) |

That is about 44k lines. It depends on `tcl-lowering`, `tcl-binding` and the
vocabulary crates, and has no dev-dependency above it.

The whole-unit tier (`taint`, `taint_interproc`, `interprocedural`,
`shimmer`, `gvn`, `var_escape`) goes into `tcl-unit` with the unit
([step 13](13-unit-and-db.md)). It is about 41k lines. This step moves it as
it is. Later, under the integration design's summary framework (INT-e),
each pass's transfer comes down to `tcl-analysis` as a `SummaryDomain` once
it stops reading a built unit, and only the solver stays in `tcl-unit`.

Small edges from the lower tier up, broken in this step:

| Edge | Fix |
|---|---|
| `value_transfer::queries::proven_values` → unit (13) | it queries a built unit; it moves to `tcl-unit` |
| `type_infer.rs` → unit (3) | the unit-level `infer_function_return_type` caller moves up; `TypeLattice` stays |
| `type_infer` → `shimmer::hints::is_pure_intrep` (1) | the hint moves to `tcl-values` |
| `semantic_analysis` → `gvn::resolved_invocation_is_*gvn_candidate` (2) | the two predicates over resolved-invocation facts move down beside `semantic_analysis` |
| `side_effects` → `taint::is_irules_dialect` (3) | becomes an environment query (item 304); until then the function moves to `tcl-model` |
| `sccp` → `interprocedural` (2) | `ModuleProcedures` in SCCP's solve inputs (`sccp.rs:1090`); SCCP defines a `ProcedureSummaries` trait for the callee summaries it reads, and the unit's `ModuleProcedures` implements it. After INT-e it reads the product `ProcSummary` (`tcl-model`), keyed by `BodyUnitRef`, and serves only the summary-refined binding tier ([step 7](07-binding-fixpoint.md#two-tiers-summary-free-and-summary-refined)) |
| `sccp`, `value_transfer` → `codegen_helpers::split_list_values` (3) | moves to `tcl-values` (list parsing) |
| `tcl_expr_eval`, `interprocedural` → `native_lowering::cells::variable_reference_place` (3) | moves down in step 4 (to `tcl-values`, or replaced by `tcl_lexer::variable_names`, as `04-tcl-values.md` decides) |
| `sccp`, `dispatch_proof`, `semantic_analysis` → `analyser::ResolvedAnalysisInput` | step 5 (`tcl-model`) |

### Public interface

```rust
// tcl_analysis::api
pub use crate::sccp::{sccp, SccpResult, FoldTrust, SemanticValueProjection, ValueFactInputs};
pub use crate::value_transfer::AnalysisContextKey;
// `TypeLattice` is in `types.rs` today; it moves to `tcl-model` (step 5).
pub use crate::semantic_analysis::SemanticAnalysisBundle;
pub use crate::executable_ir::{ExecutableFunction, ExecutableInstruction, CompletionId};
pub use crate::dispatch_proof::{DispatchEntryAssumption, SiteDispatchProof};
```

The hidden items here (`type_infer` 3, `tcl_expr_eval` 3, the rest in
`interval`/`execution` helpers) are codegen's. They become
`tcl_analysis::native` ([step 11](11-tcl-native-plan.md)).

### Consumers

- `tcl-explorer` (SCCP and executable-IR views).
- `tcl-codegen` (`sccp` 2 files, `executable_ir` 6, `semantic_analysis`).
- `bpf-tcl-ir`: it names `executable_ir` 20 times, plus `dispatch_proof`,
  `semantic_analysis` and `world_state_ssa`, so it depends on this crate.
- `tcl-lsp-db` (`sccp`) and the crates above.

### Item 117's evaluation half

Today `tcl-registry/src/value_transfer` (19.5k lines in 36 submodules) mixes
two things:

- **The vocabulary** that command specs declare: `builtins` (648 references
  from the specs), `tcllib` (31), `irules` (22), `SemanticsDeclaration`,
  `declaration`, `declared`, `inputs`, `answers`, `decline`, `route`,
  `selection`.
- **The evaluators**: `const_ops`, `regex`, `iteration`, `keyed_update`,
  `list_update`, `destructure`, `template`, `path`, `literal`, `cell_update`,
  `cell_write`, `conditional_list_*`, `partial`, `lift`, `unbind`,
  `reference_body`, `body`, `publication`.

`tcl-registry/src/resolved_invocation` (7.6k lines) evaluates a resolved
invocation's argument roles, options, case clauses and effects over a spec.

The move:

1. **The vocabulary stays in the registry core**, because 339 spec and hook
   files name it.
2. **Exact-value evaluators go to `tcl-values`**: the ones over concrete
   values with no lattice (`const_ops`, `regex`, list, dict and path
   operations, `literal`). Binding uses some of them (step 7) and the VM
   names `tcl_registry::value_transfer` in one file. A kernel below binding
   is the only home all three can reach. They are reached through
   `tcl_values::command_kernel`, the one entry, which dispatches by
   `SemanticOperationId` to `tcl-cmd-core` or a fold hook; the core's
   `CommandSemantics` speaks `ExactValue` and `Interval` from `tcl-cmd-core`
   (decision D-G, [step 4](04-tcl-values.md#open-questions)).
3. **Abstract evaluators go to `tcl-analysis`** beside its own
   `value_transfer`: `reference_body`, `body`, `publication`, `partial`,
   `lift`, `unbind`, `cell_*`, `conditional_*`, `iteration`, and the
   `resolved_invocation` evaluation. The two `value_transfer` trees become
   one module, `tcl_analysis::transfer`.
4. **Hook dispatch.** Where a spec declares an evaluator by name (SpecTcl
   packs, `tcl-spec-hooks`), the registry keeps the declaration and the
   name. The evaluator table is registered by the entry point into the
   analysis layer, as the overview's principle 1 requires.

Where today's `tcl-registry/src/value_transfer` and `resolved_invocation`
end up:

```mermaid
flowchart LR
  vocab["vocabulary: builtins, tcllib, irules, SemanticsDeclaration, answers, ..."] --> core["tcl-registry core"]
  exact["exact evaluators: const_ops, regex, list, dict and path ops, literal"] --> values["tcl-values"]
  abstract["abstract evaluators: reference_body, body, publication, partial, lift, ..."] --> transfer["tcl_analysis::transfer"]
  resolved["resolved_invocation evaluation"] --> transfer
```

**Open question:** whether the 35 references from `commands/tcl/*.rs` (19
files) into evaluator submodules are declarations or calls. Settle it with
`rg 'value_transfer::(const_ops|regex|…)::' tcl-registry/src/commands`. A
declaration's constructor type moves to the vocabulary; a call becomes a hook
registration.

**Done when** (item 117's text): `rg` finds `value_transfer` and
`resolved_invocation` evaluation only in `tcl-values` and `tcl-analysis`.
`tcl-registry/src/value_transfer` holds declaration types only.

## Work list

1. Break the small up-edges in the table above.
2. Move `value_transfer::queries`, `taint`, `taint_interproc`,
   `interprocedural`, `shimmer`, `gvn` and `var_escape` into the unit's module
   tree. In `tcl-compiler` they stay beside `compilation_unit`, which becomes
   `tcl-unit` in step 13.
3. Create `rust/tcl-analysis` with the per-function tier and the
   executable-IR group, and write `tcl_analysis::api`.
4. Rewrite the consumers (`tcl-codegen`, `tcl-explorer`, `bpf-tcl-ir`,
   `tcl-lsp-db`, and the rest of `tcl-compiler`).
5. Gates:
   - add `deny.toml` `wrappers`;
   - re-root `value-transfers` and `registry-axes` (item 255's "done when");
   - re-root `walker-ownership` and `owner-resolution`.
6. Item 117's evaluation half, steps 1–4 above, as a separate change after
   `tcl-analysis` builds.

## Verification

- `rust/tcl-analysis` builds, `value-transfers` and `registry-axes` name its
  roots, and its back-edge rows read 0.
- A failset comparison against the last green commit shows no change.
- Item 117's half: the `rg` check above, and the `value_transfers` bench
  (`tcl-compiler-it`) unchanged within noise.
- Measured:
  - cone size;
  - crates rebuilt by `cargo test -p tcl-analysis --lib --no-run` after an
    edit to `sccp/`;
  - that an edit to `analyser/` rebuilds no analysis crate;
  - that a registry command-spec edit after item 117 does not rebuild
    the evaluators' tests;
  - release analysis latency, cold and after a one-line edit;
  - the VM benchmarks.

## Risks

- **SCCP's inner loop calls value transfer and the kernel across crates.**
  Release LTO covers it; opt-level-1 test builds will be slower. Watch the
  latency record, and mark small kernel functions `#[inline]`.
- **Two-tier placement may shift.** If the unit stops reading a pass, or a
  per-function pass starts reading the unit, its tier changes. The
  `module-layers` gate reports that as a back-edge.

## As built

### 255 (4 December 2026)

Handover: [`handover/255`](../../../work/name-handling/handover/255/README.md).

- **The crate.** `rust/tcl-analysis` (106 files, about 46.6k lines) holds
  `sccp`, `value_transfer`, `type_infer`, `intervals`, `interval_bounds`,
  `static_loops`, `side_effects`, `value_shapes`, `dataflow_graph`,
  `condition_facts`, `expression_rewrite`, `scan_predicate`,
  `executable_ir`, `world_state_ssa`, `dispatch_proof` and
  `semantic_analysis`, with three modules made in this step:
  `procedure_summaries`, `scope_aliases` and `trace_facts`. Nothing of
  `tcl_expr_eval` was left to move (item 280 moved it to `tcl-values`).
- **Dependencies:** `tcl-lowering`, `tcl-binding`, `tcl-ir`, `tcl-model`,
  `tcl-values`, `tcl-source`, `tcl-names`, `tcl-expr`, `tcl-dialect`,
  `tcl-lexer`, `tcl-syntax`, `tcl-cmd-core`, `tcl-registry`,
  `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api` and `rustc-hash`;
  no dev-dependencies. A `test-support` feature carries the one fixture the
  compiler's external tests use (`executable_ir::evaluated_region_test_fixture`);
  only `tcl-compiler/test-support` enables it, so no test crate gains a
  feature edge onto it. `cargo tree -p tcl-analysis -e normal` has 67 crates
  (21 workspace crates) and no `tcl-compiler` or `tcl-catalogue`.
  `crate-layers.tsv` puts it at layer 4a, rank 7, with `tcl-compiler` at
  rank 8.
- **The back-edges, cleared** (`module-layers` before: `tcl-analysis` 50
  references in 11 pairs; after: none):
  - `value_transfer::queries::proven_values` and
    `original_diagnostic_values` read a built unit, so they are the
    compiler's `value_queries` module (unit tier), not part of the crate;
    they go to `tcl-unit` with item 258 (item 629).
    `written_before` stayed in `value_transfer::queries`.
  - `TypePropagationMetadata::for_function` became the method
    `FunctionUnit::type_propagation_metadata` in the compiler;
    `infer_function_return_type` and its `_with_results` form stay in
    `type_infer`, taking the metadata as an argument.
  - `is_pure_intrep` and the constant string forms moved to
    `tcl_values::lattice`; `split_list_values` to `tcl_values::lists`.
  - The two GVN candidate predicates moved into `semantic_analysis`.
  - `side_effects`' iRules check reads `DialectProfile::is_irules` directly
    instead of `taint::is_irules_dialect`, so nothing moved to `tcl-model`.
  - `types` (with `type_name`) and `semantic_optimisation` moved to
    `tcl-model`, as step 5 and step 12 planned.
  - SCCP and value transfer read callee summaries through
    `procedure_summaries::ProcedureSummaries`, a trait with no lifetime
    parameter that the compiler's `ModuleProcedures` implements. Its three
    callback hooks take `&mut dyn FnMut` visitors (`apply_original_*`) so
    the trait is object-safe; inherent wrappers on
    `dyn ProcedureSummaries` keep the generic `with_original_*` calls. The
    summary data types (`ProcedureCall`, `Rerun`, `RerunStance`,
    `CallTransfer`, ...) moved with the trait. The product `ProcSummary`
    keyed by `BodyUnitRef` is still INT-e's.
  - `ModuleTraceFacts` is `trace_facts`; the scope-alias scan
    (`scan_scope_aliases_with_metadata_context`,
    `statement_write_trace_targets`) left `optimiser::elimination` for
    `scope_aliases`.
  - `mixed_region_plan` stays in the compiler (rank `tcl-native-plan`).
    `semantic_analysis` hands it a provenance token through
    `SemanticAnalysisBundle::guarded_intrinsic_provenance`, and the plan
    methods are the compiler's extension trait `MixedPlans` (item 630
    moves both with item 256).
- **Visibility.** 110 declarations were widened to `pub` for the compiler
  and its consumers (75 items, 33 fields, 2 modules), plus the re-export
  lines that carry them; none for a test. Each carries a doc comment
  (`#![deny(missing_docs)]`). There is no `tcl_analysis::api`: consumers
  name the modules, as for steps 8 and 9 (item 628).
- **Gates.** `ANALYSIS_TIER_ROOTS`, the layering owners and the analysis and
  grammar source scans name the crate, so `value-transfers` and
  `registry-axes` keep their pins on the moved files; `registry-axes`'
  SCCP-owner check scans both crates. `diag-emission-check` also scans it.
  `retired-api-gate` rejects `tcl_compiler::<module>` for the 16 moved
  modules, `types` and `semantic_optimisation`, and the moved item paths.
- **Measured:** see the handover (rebuild count after an `sccp/` edit,
  cone size, failsets, bytecode).

## Corrections to the overview

- `tcl-analysis` holds the per-function tier only. `interprocedural`, `taint`,
  `taint_interproc`, `shimmer`, `gvn` and `var_escape` read built units, so
  they sit with the unit in `tcl-unit` (step 13).
- `executable_ir` belongs in `tcl-analysis`, not `tcl-native-plan`. The unit
  builds a `SemanticAnalysisBundle` from it per function. The same holds for
  `world_state_ssa`, `dispatch_proof` and `semantic_analysis`.
- Item 255's list ("SCCP, value transfer, intervals, GVN, interprocedural,
  escape, taint, side effects") should drop GVN, interprocedural, escape and
  taint, and add executable IR.

## Review fixes (26 November 2026, deep review)

- **O5:** item 117's exact evaluators are reached through `command_kernel` (D-G).
- **F2, M2:** `ProcedureSummaries` reads the product `ProcSummary` by `BodyUnitRef` and serves only the summary-refined tier; the whole-unit passes move as they are and become domains later.
