# Step 11: extract tcl-native-plan, and name the hidden API

Part of [splitting tcl-compiler](../crate-split-design.md). Plan items 256
(extract `tcl-native-plan`) and 283 (the `#[doc(hidden)] pub` items become
named API), in that order. Builds on [step 10](10-tcl-analysis.md), which
keeps executable IR in `tcl-analysis`. [Step 12](12-diagnostics-optimiser.md)
builds on it, and item 292 (`tcl-codegen` names only the crates it uses)
follows from it.

**State, 5 December 2026: items 256 and 283 built.**
`rust/tcl-native-plan` holds the native-plan modules and `mixed_region_plan`;
`target_contract` is `tcl_model::target_contract`. Until `tcl-unit` exists
(item 258) the crate depends on `tcl-compiler` in its place. The split
crates carry no `#[doc(hidden)]` item; `crate-layer` keeps it at zero. See
*As built* below.

## Problem

### The native-plan modules

The overview's list is `executable_ir`, `native_lowering`, `common_aot_plan`,
`target_contract`, `codegen_helpers` and `backend_registry`, about 20k
lines. Step 10 found that executable IR is analysis: the unit builds a
`SemanticAnalysisBundle` from it per function. The modules left here
(measured as in step 7, 26 November 2026):

| Module | Lines | Names | Named by |
|---|---|---|---|
| `native_lowering` | 5,044 | `ir`, `executable_ir`, `registry_invocation`, `command_binding`, `intervals`, `var_escape`, `semantic_optimisation` | `common_aot_plan`; the `cells` helpers are named by `tcl_expr_eval`, `interprocedural`, `native_numeric` and `math_function_binding` |
| `common_aot_plan` | 3,511 | `ir`, `registry_invocation`, `command_binding`, `var_escape`, `ssa`, `compilation_unit` (6), `semantic_optimisation` | `native_integer_proof` |
| `target_contract` | 1,174 | nothing | `backend_registry`; `bpf-tcl-ir` |
| `backend_registry` | 1,163 | `semantic_analysis`, `target_contract`, `representation_plan` | `mixed_region_plan` (1) |
| `native_integer_proof` | 1,107 | `common_aot_plan`, `intervals`, `ssa`, `cfg` | `common_aot_plan` |
| `representation_plan` | 800 | `semantic_analysis` | `common_aot_plan`, `backend_registry`, `mixed_region_plan` |
| `codegen_helpers` | 611 | nothing | `sccp`, `value_transfer` (`split_list_values`), `native_lowering` |
| `compile_84` | 157 | `segmenter`, `lowering` | `tcl-codegen` |

`common_aot_plan` names `compilation_unit`, so this crate sits above
`tcl-unit`.

Three small edges point the wrong way:

- `mixed_region_plan` (in `tcl-analysis`) → `backend_registry` and
  `representation_plan`;
- `sccp` and `value_transfer` → `codegen_helpers`;
- the analysis modules → `native_lowering::cells`.

### The hidden items

`tcl-compiler/src` has 181 `#[doc(hidden)]` attributes. They were classified
by the item each one marks, and by which crates name that item. A crate
counts only in files that also mention `tcl_compiler`. A field counts only as
`.name`.

| Item kind | Count |
|---|---|
| `fn` | 97 |
| `struct` | 26 |
| field | 19 |
| `mod` | 15 |
| `enum` | 13 |
| `use` | 9 |
| `const`, `trait` | 1, 1 |

| Where the item lands | Hidden items | Named by `tcl-codegen` | Named by nobody outside `tcl-compiler` |
|---|---|---|---|
| `tcl-binding` and the vocabulary crates | 119 (`command_binding` 62, `registry_invocation` 40, others) | 79 | 37 |
| `tcl-lowering` | 22 | 21 | 1 |
| `tcl-ir` and `lib.rs` | 13 | 11 | 2 |
| `tcl-unit` | 11 | 6 | 5 |
| `tcl-native-plan` | 9 | 8 | 1 |
| `tcl-analysis` | 7 | 6 | 1 |

- **`tcl-codegen`** names 131 of the 181, and is the only outside user of
  106. 13 of the 131 have short names (`id`, `value`, `owns`), so some of
  those matches may be false.
- **`bpf-tcl-ir` names none.** Its 9 apparent matches are common names
  (`owns`, `id`, `value`, `context`, `record`, `matches_module`), and its own
  `matches_module` is a method on `ir::SourceBpfModuleContext`. It uses about
  75 ordinary `pub` paths: `ir` 24, `executable_ir` 20, `cfg` 4,
  `dispatch_proof` 4, `rebase_script` 3, `cfg_builder` 2, `lowering` 2, and 1
  each for `target_contract`, `semantic_analysis`, `world_state_ssa`,
  `registry_invocation` and `parse_expr_for_profile`.
- **9 items are test fixtures** (`fixture_id`, `native_call_for_test`,
  `evaluated_region_test_fixture`, `unknown_history_for_test`, …).
- **47 items have no user outside `tcl-compiler`.**

So the hidden items are mostly binding's interface to native compilation,
not the native plan's. `tcl-codegen`'s most-named binding items:

- `admitted_native_compiler_invocation` (13);
- `SourceAnalysisEntry` (13), `SourceAnalysisOptions` (10);
- `ModuleCommandMutations` (11), `scan_module_command_mutations_with_bindings`;
- `SourceInvocationBinding` (10);
- `InvocationMetadataContext`, `compiled_namespace_context`,
  `NativeCompilationDependency`;
- `BodySourceProofs`, `SourceExpressionPreparation`;
- `original_native_compiler_words`;
- the `compiled_preflight::ordered_locals` fields (`frame`, `formals`,
  `locals`, `protocol`, `compilation`).

## Design

### The crate (item 256)

`rust/tcl-native-plan` takes `native_lowering`, `common_aot_plan`,
`native_integer_proof`, `backend_registry`, `target_contract`,
`representation_plan`, `codegen_helpers` (without `split_list_values`) and
`compile_84`. That is about 13.5k lines. It depends on `tcl-unit`,
`tcl-analysis`, `tcl-lowering`, `tcl-binding` and the vocabulary crates.

The three wrong-way edges:

| Edge | Fix |
|---|---|
| `mixed_region_plan` → `backend_registry`, `representation_plan` (1 each) | `mixed_region_plan` takes the backend's region policy as a parameter (a `RegionPolicy` trait in `tcl-analysis`, which `backend_registry` implements) |
| `sccp`, `value_transfer` → `codegen_helpers::split_list_values` | moves to `tcl-values` |
| analysis → `native_lowering::cells::{variable_reference_place, CellPlace}` | moves down with step 4 (`tcl-values`, or `tcl_lexer::variable_names`) |
| `semantic_analysis` → `semantic_optimisation` (1) | `semantic_optimisation` (269 lines, configuration with no dependencies) moves to `tcl-model`, not `tcl-optimiser` |

`target_contract` has no dependencies (it imports only `std`), and
`bpf-tcl-ir` names it, through `semantic_bridge.rs` only. It moves to
`tcl-model` in this step, so `bpf-tcl-ir` stops at `tcl-ir`, `tcl-lowering`
and `tcl-model` (INT-k; integration C31). `backend_registry` and
`tcl-codegen`'s WASM pipeline name it there.

### Named API (item 283)

Each crate gets one module per consumer role, and no hidden items:

| Crate | Module | Takes |
|---|---|---|
| `tcl-binding` | `native` | the compiler-facing binding facts: admission (`admitted_native_compiler_invocation`, `NativeCompilationDependency`), the compiled preflight (`SourceCompilerLocalInventory`, `OriginalFormalTopology`, `SourceCompilerFormalOwner`), mutation scans (`ModuleCommandMutations`, `scan_module_command_mutations_with_bindings`), metadata (`InvocationMetadataContext`, `compiled_namespace_context`), source words (`original_native_compiler_words`, `BodySourceProofs`) |
| `tcl-lowering` | `native` | `build_cfg_codegen_with_registry_and_context`, `prepare_cfg_context_bundle`, the `cfg_lower` and `summary_candidates` modules, `native_byte_compilation`'s plan (`NativeByteCommandPlan`, `native_byte_command_plan`), `ResolvedLowering`, `extract_proved_expr_arg`, `finish_module` |
| `tcl-ir` | `api` | `original_source_procedure_bodies`, `native_source_procedure_bodies_for_compilation`, `unanimous_statement_source_tokens`, `rebase` (from `lattice_rebase`); `tcl-source`'s `limits` (today `depth_guard`) |
| `tcl-analysis` | `native` | `eval_native_constant`, `NativeConstantResult`, `original_literal_argument_contents` |
| `tcl-unit` | `native` | `FunctionUnit::function`, `source_config`, `source_metadata_input` as getters |
| `tcl-native-plan` | `api` | `direct_call_argument_value`, `original_direct_expression_body_operations`, `variable_word_place`, `name_data_place`, `VariableWordDecline`, `compile_failure` |

Rules:

- **Fields become getters.** The 19 hidden `pub` fields, such as
  `ordered_locals::SourceCompilerLocalInventory { frame, formals, locals,
  protocol, compilation, .. }`, become private fields with `pub fn` getters.
  Codegen reads them and does not build them.
- **Unused items become private.** The 47 items no outside crate names become
  `pub(crate)`, or are deleted if nothing inside uses them either.
- **Fixtures stay with their tests.** The 9 test fixtures are not widened
  and are not put behind a `test-support` feature (owner rule, AGENTS.md
  "What tests test"). Each test that uses one is rewritten against the
  crate's public API, or against an oracle or conformance row, and moves to
  the `-it` crate; a test that only pins internals stays a `#[cfg(test)]`
  unit test in the owning crate, or is listed for deletion.
- **Hidden modules are replaced.** The 15 hidden `mod` items (`compile_84`,
  `depth_guard`, `environment_ingress`, `lattice_rebase`,
  `native_byte_compilation`, `compiled_preflight`, `compiler_inventory`,
  `formal_topology`, `runtime_entry`, …) are not made public. Their
  codegen-facing items are listed in the modules above.
- **The ratchet.** `rg '#\[doc\(hidden\)\]'` over the split crates' `src`
  must find none outside `test-support` items (item 283's "done when"). A
  gate rule keeps it at zero.

One struct, before and after (two of its seven hidden fields shown):

**Before:**

```rust
// tcl-compiler: command_binding/compiled_preflight/ordered_locals.rs
#[doc(hidden)]
pub struct SourceCompilerLocalInventory {
    #[doc(hidden)]
    pub frame: crate::var_resolve::VariableExecutionFrame,
    #[doc(hidden)]
    pub locals: Vec<Option<NameBytes>>,
    // chunk, config, compilation, protocol, formals: also hidden pub fields
}

// tcl-codegen
let frame = &locals.frame;
```

**After:**

```rust
// tcl-binding, reached through tcl_binding::native
pub struct SourceCompilerLocalInventory {
    frame: tcl_names::variable::VariableExecutionFrame,
    locals: Vec<Option<NameBytes>>,
    // ...
}
impl SourceCompilerLocalInventory {
    #[inline]
    pub fn frame(&self) -> &VariableExecutionFrame { &self.frame }
    #[inline]
    pub fn locals(&self) -> &[Option<NameBytes>] { &self.locals }
}

// tcl-codegen
let frame = locals.frame();
```

### Consumers

- **`tcl-codegen`** depends on `tcl-native-plan`, `tcl-unit`, `tcl-analysis`,
  `tcl-lowering`, `tcl-binding` and `tcl-ir` (item 292). It needs `tcl-unit`
  because 27 of its files name `compilation_unit` today. Measure whether it
  could drop `tcl-unit` by building through `tcl-native-plan`'s entry.
- **`tcl-explorer`** reads plans through `tcl-native-plan` (item 294).
- **`bpf-tcl-ir`** needs `tcl-ir`, `tcl-lowering` and `tcl-model`
  (`target_contract`). Its `executable_ir` use is in `semantic_bridge.rs`,
  which only its tests call; plan item 464 wires it in or deletes it, and
  its diagnostics go to `bpf-tcl-rules` above `tcl-diagnostics`.

The two native consumers' crates after the split (each arrow points at the
crate depended on). `tcl-codegen` is drawn as one crate; under the owner
decision below, its drivers move to `tcl-compile`:

```mermaid
flowchart TB
  codegen["tcl-codegen"]
  bpf["bpf-tcl-ir"]
  nativePlan["tcl-native-plan"]
  unit["tcl-unit"]
  analysis["tcl-analysis"]
  lowering["tcl-lowering"]
  binding["tcl-binding"]
  ir["tcl-ir"]
  codegen --> nativePlan
  codegen --> unit
  codegen --> analysis
  codegen --> lowering
  codegen --> binding
  codegen --> ir
  model["tcl-model: target_contract"]
  bpf --> model
  bpf --> lowering
  bpf --> ir
  nativePlan --> unit --> analysis --> lowering --> binding --> ir --> model
```

## Work list

1. Move `split_list_values` to `tcl-values`, `cells` down with step 4,
   `semantic_optimisation` to `tcl-model`, and add the region-policy trait.
2. Create `rust/tcl-native-plan` with the modules above.
3. Item 283, crate by crate, starting from the bottom (`tcl-ir`, then
   `tcl-binding`, `tcl-lowering`, `tcl-analysis` and `tcl-unit`, then this
   crate):
   - write the `native` or `api` module;
   - convert the hidden items;
   - rewrite `tcl-codegen` and `tcl-explorer` onto the named paths.
4. Gates: add `deny.toml` `wrappers` for `tcl-native-plan`, and add a
   `doc(hidden)` ratchet at 0 for the split crates.

## Verification

- `rust/tcl-native-plan` builds, and `tcl-codegen` and `bpf-tcl-ir` name no
  `tcl_compiler::` path for these modules (item 256).
- `rg '#\[doc\(hidden\)\]'` over every split crate's `src` finds only
  `test-support` items (item 283).
- `tcl-codegen`'s tests and the bytecode comparison (`bytecode-compare`
  skill, 8.4–9.1) are unchanged.
- Measured:
  - `tcl-codegen`'s cone before and after;
  - crates rebuilt after an analyser edit with `cargo test -p tcl-codegen
    --no-run` (expected: no codegen crate);
  - the VM benchmarks and AOT compile time, on release builds.

## Risks

- **Codegen churn.** 131 item paths in `tcl-codegen` change at once. Do it
  per crate, in step 3's order, so each change is reviewable.
- **Getters on hot structs** (`SourceCompilerLocalInventory`) need `#[inline]`, or the
  opt-level-1 test builds slow down.

## Corrections to the overview

- `executable_ir` is not in `tcl-native-plan` (see step 10). This crate sits
  above `tcl-unit`, not beside `tcl-analysis`.
- "The roughly 150 `#[doc(hidden)] pub` items made for codegen": 131 of the
  181 are named by `tcl-codegen`, and 119 of the 181 are in binding, not in
  native-plan modules.
- `bpf-tcl-ir` does not "build against `tcl-ir` and `tcl-native-plan` only".
  It lowers, builds CFGs and reads executable IR.
- `semantic_optimisation` goes to `tcl-model`, not `tcl-optimiser`. It is
  pass configuration with no dependencies, and executable-IR analysis
  reads it.

## Owner decision (26 November 2026)

`tcl-codegen` splits into the emitters (`tcl-codegen`) and a driver crate (`tcl-compile`) above the unit crate, per [292](../../build-time/292-codegen.md). Where this doc keeps one `tcl-codegen`, read it as the emitter crate. The driver modules (`compile_service`, the WASM pipeline, `inlining`) go to `tcl-compile`.

## Review fixes (26 November 2026, deep review)

- **O9:** `target_contract` moves to `tcl-model`; `bpf-tcl-ir` no longer depends on this crate or `tcl-analysis`; BPF diagnostics go to `bpf-tcl-rules`.

## Review fixes (26 November 2026, deep review)

- W1: the fixture bullet no longer prescribes `test-support`; fixtures follow AGENTS.md "What tests test" (public API or oracle rows; internals stay `#[cfg(test)]`).

## As built

### 256 (4 December 2026)

Handover: [`handover/256`](../../../work/name-handling/handover/256/README.md).

- **The crate.** `rust/tcl-native-plan` (29 files, about 15.1k lines) holds
  `native_lowering`, `common_aot_plan`, `native_integer_proof`,
  `backend_registry`, `representation_plan`, `codegen_helpers`,
  `compile_84` and `mixed_region_plan` with its `MixedPlans` extension trait
  (item 632). `var_escape::original_slots`, which only the AOT plan reads,
  moved with it as `original_slots`. `target_contract` moved to `tcl-model`.
- **Above the compiler, not beside the unit.** `common_aot_plan`,
  `native_integer_proof` and `native_lowering::elide` read
  `compilation_unit` and `var_escape`, which are still in `tcl-compiler`, and
  nothing left in `tcl-compiler` names a native-plan module. So the crate
  depends on `tcl-compiler` as a stand-in for `tcl-unit`, at layer 4a rank 9,
  and swaps that edge for `tcl-unit` when item 258 builds it. The work list's
  step 1 was already done by items 255 and 280 (`split_list_values`, `cells`,
  `semantic_optimisation`); the `RegionPolicy` trait is not needed because
  `mixed_region_plan` moved into this crate rather than into `tcl-analysis`.
- **Dependencies:** `tcl-compiler`, `tcl-analysis`, `tcl-lowering`,
  `tcl-binding`, `tcl-model`, `tcl-values`, `tcl-source`, `tcl-names`,
  `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-registry`,
  `tcl-native-model`, `tcl-core-types`, `tcl-runtime-api` and
  `tcl-bytecode-tables`; no features, no dev-dependencies, no
  `tcl-catalogue`.
- **Consumers** name `tcl_native_plan::<module>`: `tcl-codegen`,
  `tcl-compile`, `tcl-explorer`, `tcl-codegen-it` and `tcl-compiler-it`.
  `bpf-tcl-ir` names `tcl_model::target_contract` and gains no native-plan
  edge. `retired-api-gate` rejects the old `tcl_compiler::` paths.
- **Visibility.** One field widened (`UnitCallerScope::proc_binding_trust`,
  read by the AOT plan). The hidden items moved as they were; item 283 names
  them.

### 283 (5 December 2026)

Handover: [`handover/283`](../../../work/name-handling/handover/283/README.md).

- **Measured first.** At `d660e4861a` the split crates held 199
  `#[doc(hidden)]` attributes: `tcl-binding` 113, `tcl-lowering` 23,
  `tcl-names` 22, `tcl-compiler` 18, `tcl-native-plan` 7, `tcl-values` 6,
  `tcl-analysis` 4, `tcl-model` 3, `tcl-ir` 2, `tcl-source` 1; `tcl-codegen`
  and `tcl-compile` none. Every hidden item was narrowed to `pub(crate)` and
  restored only where the workspace (all targets, with each dev feature on)
  failed to build. Of the 199: 149 items are public, named API; 35 are
  crate-private (12 modules, 12 types and functions, 11 fields); 8 were
  facade re-exports (crate-private, or deleted where callers name the owner);
  7 marked `#[cfg(test)]` items and simply went.
- **Who names them.** Since the design's count (26 November), item 292 moved
  the drivers to `tcl-compile` and most of the codegen-facing binding items
  (`admitted_native_compiler_invocation`, `SourceAnalysisEntry`,
  `ModuleCommandMutations` and the rest) had already stopped being hidden.
  What remained hidden were mostly binding's queries read by the crates just
  above it (`tcl-lowering`, `tcl-analysis`, `tcl-compiler`,
  `tcl-native-plan`) and methods on vocabulary types.
- **The modules.** `tcl_binding::native` (46 names: native admission and
  compiled-namespace metadata, the compiled preflight's
  `SourceCompilerLocalInventory` and `SourceCompilerFormalOwner`,
  `SourceCompilerInvocation`, the mutation scan, the source procedure-call and
  word-data queries, `ResolvedCommandTarget`, `OriginalFormalTopology`,
  `ReachedProcedureCall`, the host-structure trace), `tcl_lowering::native`
  (12: the codegen CFG build, the prepared-context bundle, the native
  byte-command plan, `matches_foreach_header`, the command-at-time script
  helpers, `is_effect_marker`, `folded_literal_reads_apart`),
  `tcl_analysis::native` (the original literal-argument decoder) and
  `tcl_native_plan::api` (19: the integer-add proof, `compile_failure`,
  `direct_call_argument_value`, `original_direct_expression_body_operations`,
  `name_data_place`). Consumers name these paths; the hidden facade
  re-exports they used are crate-private or gone.
- **Hidden modules are private.** `compile_84`, `native_integer_proof`,
  `formal_topology`, `compiled_preflight` (with `ordered_locals`),
  `compiler_inventory`, `lattice_rebase`, `runtime_entry`, `cfg_lower`,
  `execution_regions`, `source_body_syntax` and `summary_candidates` are no
  longer public.
- **Vocabulary crates.** The hidden items in `tcl-names`, `tcl-values`,
  `tcl-model`, `tcl-ir` and `tcl-source` were methods on public vocabulary
  types and free items in already-public modules
  (`tcl_values::references::{variable_word_place, variable_reference_place,
  VariableWordDecline}`, `tcl_values::expr::{eval_native_constant,
  NativeConstantResult}`, `tcl_names::command::SourceCommandKey`,
  `tcl_source::limits::MAX_EXPR_NODE_DEPTH`,
  `tcl_model::environment_ingress::authoring_*`). They are public where they
  are, without an `api` module. `tcl_model::environment_ingress`'s hidden
  re-exports of `tcl_registry::model::ingress` are gone: callers name the
  registry seam directly.
- **Fields.** `SourceCompilerLocalInventory`'s seven fields and
  `SourceCommandBindings::compiler_invocations` became crate-private behind
  `#[inline]` getters; `SourceCompilerInvocation`'s fields became
  crate-private with `source_locals()` and `structured()`. Hidden fields whose
  struct siblings are ordinary public fields stay public fields
  (`FunctionUnit::{source_metadata_input, source_config}`,
  `FunctionFacts::metadata_context`, `ResolveContext::original_formal_topology`
  and others): `FunctionUnit` already has `source_metadata_input()` and
  `source_lexer_config()`, and tests write those fields to build foreign
  inputs.
- **`test-support` items** (`test_body_identity`, `function`,
  `analyse_in_extensible_host_for_test`, `evaluated_region_test_fixture`,
  `unknown_history_for_test`, `native_call_for_test`, `unique_display`) keep
  their feature gate and lose the attribute; no gate or feature edge was
  added.
- **Ratchet.** `crate-layer` rejects `#[doc(hidden)]` in the twelve split
  crates' `src` unless its attribute stack carries a `test-support` `cfg`
  (`xtask/src/semantic_ownership/layering/hidden_api.rs`).

