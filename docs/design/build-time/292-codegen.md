# `tcl-codegen` after the compiler split

Status: plan item 292, the rest of the workspace beside item 90. It builds on
step 11 (items 256 and 283, `tcl-native-plan` and named API), step 6 (item
252, `tcl-ir`), steps 9–10 (items 254 and 255, `tcl-lowering` and
`tcl-analysis`) and step 13 (item 258, the unit crate), all in the
[crate-split overview](../compiler/crate-split-design.md). Item 296's
`test-support` decision ([levers](296-300-build-levers.md#296-test-support-feature-unification))
applies to its dev-dependency. Items 272 and 271's test crates and item 294's
explorer work build on it.

State after item 258. `tcl-compile` holds the compile service and inlining.
The WASM pipeline lives with the emitters. `tcl-codegen` reaches `tcl-unit`
both directly and through `tcl-native-plan`. The WASM planner and emitter
read retained per-function facts and body receipts from `CompilationUnit`.
The native-plan proofs use the same unit's caller scope, escape facts and
function lattice. Item 659 tracks the verification, and item 50 owns the
annotated-command reads that would narrow the emitter inputs further.
The `tcl-compile` WASM linking test now imports only the linking fixture, so
it has no `tcl-diagnostics` dev-dependency. The plan's warm analyser edit
now rebuilds neither the driver nor the emitter. It rebuilds the diagnostics
library and its test harness in 84.98 s. The unit-crate dependency remains.

## Problem

`tcl-codegen` is 68,643 lines in 144 `src` files, of which 41 files and 16,521
lines are named as tests, plus 23,659 lines in 52 `tests/` files with 815
tests. Its normal dependencies are `tcl-compiler`, `tcl-registry` and seven
small crates (`Cargo.toml:34–43`). Its dev-dependencies are `tcl-compiler` with
`features = ["test-support"]`, `tcl-test-support` and `tcl-vm`
(`Cargo.toml:46–49`). Its 8 direct dependents, 15 transitive, are:

- `tcl-cli`;
- `tcl-debugger`;
- `tcl-engine-tclvm`;
- `tcl-explorer`;
- `tcl-fuzz`;
- `tcl-irule-test`;
- `tcl-mcp`;
- `tcl-vm-cli`.

Item 292 says codegen will name only `tcl-native-plan`, `tcl-lowering`,
`tcl-analysis` and `tcl-ir` after step 11. The code says otherwise. Files not
named as tests reference these `tcl_compiler` modules (`rg -o`, 26 November
2026; inline `#[cfg(test)]` modules included, so the counts are upper bounds):

| Target crate (overview) | Modules and references |
|---|---|
| `tcl-ir` | `ir` 177, `cfg` 42, `expr_ast` 17 |
| `tcl-native-plan` | `native_lowering` 46, `executable_ir` 17, `native_compilation_admission` 15, `native_byte_compilation` 12, `common_aot_plan` 10, `mixed_region_plan` 5, `backend_registry` 5, `native_integer_proof` 4, `codegen_helpers` 4, `target_contract` 2 |
| `tcl-lowering` | `cfg_builder` 28, `lowering` 21, `ssa` 3, `lattice_rebase` 3, `lowering_hooks` 1 |
| `tcl-analysis`, `tcl-values` | `tcl_expr_eval` 10, `var_escape` 5, `interprocedural` 3, `type_infer`, `intervals`, `analyses::{ConstValue, LatticeValue}` |
| `tcl-source` | `word_subst` 18, `segmenter` 3 |
| **`tcl-binding`** | `command_binding` 86, `registry_invocation` 67, `environment_ingress` 15, `site_claims` 5, `signature_scan` 2, `var_refs` 2, `const_subst` 2 |
| **`tcl-model` / `tcl-diagnostics`** | `analyser` 9 (`ResolvedAnalysisInput` in production; `Analyser::new` in tests) |
| **`tcl-optimiser`** | `semantic_optimisation` 5 (re-exported at `codegen/wasm/mod.rs:48`) |
| **the unit crate** | `compilation_unit` 18, `semantic_analysis` 1 |

The binding calls are functions, not only types:

- `scan_module_command_mutations_with_bindings`;
- `admitted_native_compiler_invocation` (13);
- `compiled_namespace_context`;
- `original_native_compiler_words`;
- `SourceInvocationBinding::proved_execution_target`.

The unit-crate calls build whole units:

- `CompilationUnit::build_for` (`codegen/emitter/try_blocks.rs:227`);
- `build_with_context_registry` (`inlining/frame.rs:915`, `:1026`, `:1056`);
- `build_with_analysis_input` (`inlining/reference.rs:325`);
- `UnitBuildOptions` (`codegen/wasm/pipeline.rs:865`, `:1117`).

The reason is that `tcl-codegen` holds two things:

1. **Emitters:** IR and native plans to bytecode or WASM.
2. **Drivers:** Tcl source to a module. They run the whole pipeline (unit
   build, semantic optimisation, inlining with callee units).

The drivers are:

- `compile_service` (3.8k lines; `BytecodeCompileService`);
- the WASM `pipeline` (in `codegen/wasm`, 12.6k lines in all);
- `inlining` (8.6k lines).

A script's path through both halves:

```mermaid
flowchart LR
  source["Tcl source"]
  unit["unit build: CompilationUnit::build_for, build_with_analysis_input"]
  opt["semantic optimisation"]
  inline["inlining, with callee units"]
  ir["IR and native plans"]
  bytecode["bytecode emitter: ModuleAsm"]
  wasm["WASM emitter: WasmModule"]
  source --> unit
  unit --> opt
  opt --> inline
  inline --> ir
  ir --> bytecode
  ir --> wasm
  subgraph drivers["drivers: compile_service, pipeline, inlining"]
    unit
    opt
    inline
  end
  subgraph emitters["emitters: codegen"]
    bytecode
    wasm
  end
```

Its consumers use the drivers almost exclusively:

| Consumer | Uses |
|---|---|
| `tcl-vm` tests (57), `tcl-engine-tclvm` (5), `tcl-irule-test` (4), `tcl-debugger`, `tcl-vm-cli`, `tcl-db` tests | `compile_service` |
| `tcl-cli` (3), `tcl-mcp` (4) | `codegen::wasm::{compile_wasm, WasmCompileOptions, WasmSemanticDecline, WasmModule}` |
| `tcl-explorer` (14 + 1), `tcl-fuzz` (3 + 2) | emitters (`codegen_module`, `format::format_module_asm_named`, `ModuleAsm`, `Instruction`) and `compile_service` |

So no extraction alone makes `tcl-codegen` depend on only the four crates:
the drivers need the unit crate by definition.

## Design

### Two crates

| Crate | Holds | Depends on | Consumers |
|---|---|---|---|
| `tcl-codegen` (emitters) | `codegen` minus the WASM `pipeline` driver: bytecode and WASM emission, peephole, operand widths, format | `tcl-ir`, `tcl-native-plan`, `tcl-lowering`, `tcl-analysis`, `tcl-values`, `tcl-model`, `tcl-bytecode`, the registry core | `tcl-compile`, `tcl-explorer`'s bytecode view (item 294), `tcl-fuzz`'s emitter differential |
| `tcl-compile` (new; drivers) | `compile_service`, the WASM `pipeline` and `compile_wasm`, `inlining` | the unit crate, `tcl-optimiser`, `tcl-codegen` | `tcl-engine-tclvm`, `tcl-vm-cli`, `tcl-debugger`, `tcl-irule-test`, `tcl-cli`, `tcl-mcp`, `tcl-fuzz`, and the test crates `tcl-vm-it` and `tcl-db-it` |

Before, every consumer takes the one crate, and through it the whole compiler:

```mermaid
flowchart TB
  drivers["tcl-engine-tclvm, tcl-vm-cli, tcl-debugger, tcl-irule-test, tcl-cli, tcl-mcp"]
  emitterUsers["tcl-explorer, tcl-fuzz"]
  codegen["tcl-codegen: emitters and drivers"]
  compiler["tcl-compiler, 564k production lines"]
  drivers --> codegen
  emitterUsers --> codegen
  codegen --> compiler
```

After, the emitters sit beside the analyser and the optimiser, not under
them, so an edit to either rebuilds `tcl-compile` and not `tcl-codegen`. The
crate order is CSD's, which draws `tcl-native-plan` over the unit crate (see
Open questions):

```mermaid
flowchart TB
  drivers["tcl-engine-tclvm, tcl-vm-cli, tcl-debugger, tcl-irule-test, tcl-cli, tcl-mcp"]
  explorer["tcl-explorer"]
  fuzz["tcl-fuzz"]
  compile["tcl-compile (new): drivers"]
  codegen["tcl-codegen: emitters"]
  optimiser["tcl-optimiser"]
  diagnostics["tcl-diagnostics: the analyser"]
  nativePlan["tcl-native-plan"]
  unitCrate["the unit crate"]
  lower["tcl-analysis, tcl-lowering, tcl-binding, tcl-ir, tcl-model, tcl-values"]
  drivers --> compile
  fuzz --> compile
  fuzz --> codegen
  explorer --> codegen
  compile --> codegen
  compile --> optimiser
  compile --> unitCrate
  codegen --> nativePlan
  codegen --> lower
  nativePlan --> unitCrate
  optimiser --> unitCrate
  diagnostics --> unitCrate
  unitCrate --> lower
  classDef new stroke-width:2px;
  class compile new;
```

### Layers and edges

The two crates sit in the workspace overview's layers like this:

| Crate | Layer | May depend on | Never depends on |
|---|---|---|---|
| `tcl-codegen` | 5, back ends, ranked below `tcl-compile` | `tcl-ir`, `tcl-native-plan`, `tcl-lowering`, `tcl-analysis`, `tcl-values`, `tcl-model`, `tcl-bytecode`, the registry core | `tcl-optimiser`, `tcl-diagnostics`, `tcl-db`, any surface or catalogue crate; `tcl-binding` and `tcl-unit` once item 50's annotated commands land (see Open questions on `tcl-native-plan`) |
| `tcl-compile` | 5, ranked above `tcl-codegen` and below the engine hosts that use it (`tcl-engine-tclvm`) | `tcl-codegen`, `tcl-unit`, `tcl-optimiser`, and what `tcl-codegen` may name | `tcl-diagnostics`, `tcl-db`, any surface or catalogue crate |

- `tcl-compile` is not a layer-4a compiler crate: it depends on
  `tcl-codegen`, which is in layer 5, and a crate may depend only on lower
  layers or lower ranks.
- It does depend on `tcl-optimiser`, because the drivers run semantic
  optimisation. The rule "codegen never depends on the optimiser" is the
  emitter crate's, not the driver's.
- Neither crate depends on an engine. `tcl-vm` stays a dev-dependency of
  the emitters only.

A consumer's import changes crate. The module paths inside `tcl-compile` are
a sketch:

**Before:**

```rust
// rust/tcl-engine-tclvm/src/lib.rs:70
use tcl_codegen::compile_service::BytecodeCompileService;
// rust/tcl-mcp/src/tools/transforms.rs:153
let mut wasm = tcl_codegen::codegen::wasm::compile_wasm(
```

**After:**

```rust
use tcl_compile::compile_service::BytecodeCompileService;
let mut wasm = tcl_compile::wasm::compile_wasm(
```

### Binding facts reach the emitters as IR

The emitters' binding calls answer per-site questions: is this invocation
admitted to native compilation, what is its namespace context, what is its
proved target? Item 50 carries those answers on the annotated command in
`tcl-ir`. `SourceInvocationBinding` evolves into the annotated command, and
items 248 and 252 decide its home. Where an answer is a plan decision, item 256
puts it in `tcl-native-plan`'s inputs instead. So the 160 `command_binding`
and `registry_invocation` references become reads of `tcl-ir` and
`tcl-native-plan` data. Any call still made by the emitters after step 11 moves
to `tcl-compile`, which may call binding through the unit crate.

`ResolvedAnalysisInput` is an analysis input, so it moves to `tcl-model`, as
the overview's table already says. `try_blocks.rs:227`'s unit build is inside
a test block and moves with the tests.

### The `test-support` dev-dependency on `tcl-compiler`

Today `tcl-codegen`'s tests enable `tcl-compiler/test-support`. It gates 9
items: `SourceAnalysisEntry` constructors, a `unit_queries` accessor, `ir`
span fixtures, `execution_region`, `procedure_identity`,
`native_integer_proof`, `interprocedural`'s `test_body_identity` and
`var_refs::variable_name_role_words`. That costs a second build of the 564k
production lines of `tcl-compiler`, and of `tcl-codegen`, in any worktree that
tests codegen and also builds something else that uses the compiler. The
build-test-cost record shows three `tcl-compiler` incremental directories in
one target.

After the split, each fixture belongs to the crate of the item it builds:

- `tcl-ir`: span fixtures and procedure identity;
- `tcl-native-plan`: execution region and integer proof;
- `tcl-analysis`: body identity;
- `tcl-binding`: `SourceAnalysisEntry` and `var_refs`;
- the unit crate: `unit_queries`.

**Decision: these fixtures are `#[doc(hidden)] pub` with no feature,** following
item 296's recommendation. Two reasons:

- Each is a constructor or accessor of a few lines.
- With the feature, every crate gets a second variant of itself and everything
  above it.

Item 283's "no `#[doc(hidden)]` outside `test-support` items" gate then reads a
`// test-support` marker comment, not the feature, and `retired_api_gate` checks
that only `tests/`, `-it` crates and `src/tests` name such items. If the owner
keeps the feature instead, item 259's script records the duplicate's cost and
item 296 accepts it in its design.

### Decisions

- **Split drivers from emitters** rather than shrink codegen's dependency list
  by moving code into lower crates. A driver depends on the whole pipeline; that
  is what it is for.
- **The new crate is named `tcl-compile`.** It names what its consumers ask
  for: compile this script.
- **Remove the façades** `codegen::helpers` (`codegen/mod.rs:42–43`, a
  re-export of `tcl_compiler::codegen_helpers`) and the
  `semantic_optimisation` re-export (`codegen/wasm/mod.rs:48`). Consumers name
  `tcl-native-plan` and `tcl-optimiser` directly (item 90's no-façade rule).
- **`tcl-vm` stays a dev-dependency of the emitter crate** for tests that run
  emitted bytecode. `tcl-vm` depends on neither crate, so this causes no
  cascade. Item 291 shrinks it.

### Open questions

- Is any part of `inlining` an IR-to-IR pass that needs no unit build? If so, it
  could live in the emitter crate. The question is what `inlining/frame.rs`
  needs callee units for: if only callee IR, a `CalleeBodies` input built by
  `tcl-compile` replaces the three unit builds. The inventory under item 283
  answers it.
- Does `tcl-native-plan` depend on the unit crate? CSD's target diagram
  draws `tcl-native-plan` → `tcl-unit`, and its layer list puts the unit
  crate below the native plan. If so, the emitters reach the unit crate
  through `tcl-native-plan`, and the first "done when" line below cannot
  pass as written. Either the native plan drops that edge (its plan inputs
  arrive as data from `tcl-compile`) or the line drops "unit crate" and
  `tcl-binding`, keeping `tcl-diagnostics` and `tcl-optimiser`. Settle with
  step 11's inventory of what `tcl-native-plan` calls in the unit.
- Which of the 160 binding references are on the annotated command after item
  50? Recount when item 252 lands, with
  `rg 'tcl_binding::' rust/tcl-codegen/src`.

## Work list

1. After item 252: re-point `ir`, `cfg` and `expr_ast` to `tcl-ir`.
2. After items 254–256: re-point lowering, analysis and native-plan paths.
   Replace `codegen::helpers` users with `tcl_native_plan::codegen_helpers`.
3. With item 50 and item 283: move emitter binding calls to annotated-command
   reads or native-plan inputs. Record each remaining one.
4. Create `rust/tcl-compile`. Move `compile_service`, `codegen/wasm/pipeline.rs`
   with `compile_wasm` and its options, and `inlining`. Rewrite the consumers in
   the same change; there is no re-export left behind.
5. Move the per-crate fixtures and drop `features = ["test-support"]`.
6. Re-key the shard map, heavy tests, `wasm-real-link`'s `-p` and the path filters
   that name `rust/tcl-codegen` (build-test-cost item 4 lists them) for the new
   crate.

## Verification

Done when (item 292's own, tightened):

- `cargo tree -p tcl-codegen -e normal` lists no `tcl-compiler` (unit crate),
  `tcl-binding`, `tcl-diagnostics` or `tcl-optimiser`;
- an analyser edit (item 259's `analyser` edit) compiles no `tcl-codegen`
  unit; it does compile `tcl-compile`, and the record says so;
- `cargo tree -p tcl-codegen -e dev --depth 1` lists no `test-support` feature
  on any split crate;
- the moved tests give the same outcomes by name (`failset.py compare`).

Measurements: the units item 259's script rebuilds after the analyser and
lexer edits, before and after, and the WASM output of `wasm-real-link`
unchanged byte for byte on its fixtures.

## Risks

- **Two crates where consumers expect one.** Both are named in each consumer's
  manifest. `tcl-explorer` needs both, which item 294 plans for.
- **Generic code instantiated downstream** (the overview's risk) grows with one
  more boundary. Watch release binary size and the WASM builds.
- **Tests that span both.** Emitter tests that build units today (the
  `structured.rs` and `try_blocks.rs` test blocks) move to `tcl-compile`'s tests
  or use `tcl-lowering` fixtures directly.

## Corrections to the overview

- Item 292's list (`tcl-native-plan`, `tcl-lowering`, `tcl-analysis`, `tcl-ir`)
  holds only for the emitters. The drivers need the unit crate and
  `tcl-optimiser`, and the emitters need binding until item 50's annotated
  commands carry its answers. Item 292 should name the driver crate.
- The brief for this design listed `tcl-native-plan`, `tcl-lowering` and
  `tcl-ir` only. The code also needs `tcl-analysis` and `tcl-values` (value
  facts and escape), and `tcl-model` (`ResolvedAnalysisInput`).

## Owner decision (26 November 2026)

The split is adopted. `tcl-codegen` keeps the emitters, and the new `tcl-compile` crate holds the drivers above the unit crate. Step 11 follows this design.

## Review fixes (26 November 2026, deep review)

- **O7:** `tcl-compile` sits in layer 5 ranked above `tcl-codegen`, not in layer 4a; it depends on `tcl-optimiser` and the unit crate, while the emitters do not ("Layers and edges"). The overview and the integration design's edge table follow by handoff.

## As built

### 292 (4 December 2026)

Handover: [`handover/292`](../../work/name-handling/handover/292/README.md).

- **`rust/tcl-compile`** (32 files, about 11.3k lines with its tests) holds
  `compile_service` (with `application_input` and `native_procedure_source`)
  and `inlining`, moved unchanged apart from paths. Its integration test
  `wasm_real_link` (and the `common` and `support` fixtures beside it) moved
  from `tcl-codegen/tests`, so the `wasm-real-link` CI job runs
  `-p tcl-compile`. Dependencies: `tcl-codegen`, `tcl-compiler`,
  `tcl-native-plan`, `tcl-lowering`, `tcl-binding`, `tcl-model`, `tcl-ir`,
  `tcl-source`, `tcl-names`, `tcl-dialect`, `tcl-lexer`, `tcl-syntax`,
  `tcl-bytecode`, `tcl-registry`, `tcl-native-model`, `tcl-core-types`,
  `tcl-runtime-api`, `rustc-hash`; dev: `tcl-vm`. Layer 5, rank 2 (between
  `tcl-codegen` and `tcl-engine-tclvm`, which moved to rank 3;
  `tcl-spec-hooks` to rank 4).
- **`tcl-codegen`** keeps `codegen`, including the WASM pipeline
  (`codegen::wasm::compile_wasm`). It no longer depends on `tcl-ir` or
  `rustc-hash`, and its dev-dependencies are `tcl-vm` alone: its tests no
  longer enable `tcl-compiler/test-support`, so its `crate-layer-exceptions`
  row is gone. `inlining::reference::claim_for` became the emitter's private
  `reference_claim`; `native_substitution` calls `tcl_binding`'s
  `native_entry_config`/`native_entry_options` directly rather than through
  `BytecodeCompileService`; the emitter-test fixture no longer installs a
  compile service for a setup that never ran.
- **Façades removed:** `codegen::helpers` (users name
  `tcl_native_plan::codegen_helpers`) and `codegen::wasm`'s
  `SemanticOptimisationConfig`/`SemanticOptimisationPassId` re-export (users
  name `tcl_model::semantic_optimisation`). `retired-api-gate` rejects
  `tcl_codegen::compile_service`, `tcl_codegen::inlining`,
  `codegen::wasm::SemanticOptimisation{Config,PassId}` and `codegen::helpers::`.
- **Consumers.** `tcl-engine-tclvm`, `tcl-debugger`, `tcl-irule-test` and
  `tcl-vm-wasm` swapped `tcl-codegen` for `tcl-compile`; `tcl-explorer`,
  `tcl-fuzz`, `tcl-codegen-it`, `tcl-vm-it` and `tcl-spectcl-it` name both;
  `tcl-vm-cli` names `tcl-compile` and keeps `tcl-codegen` only as a
  dev-dependency of its `eval` example. `tcl-cli` and `tcl-mcp` use only
  `compile_wasm` and the emitters, so they depend on `tcl-codegen` alone.
- **Visibility:** three declarations widened, all because `tcl-compile`
  calls them: `codegen::native_substitution` (module),
  `native_substitution::compile` and `emitter::module_manifest`.

Departures:

1. **The WASM pipeline stays in `tcl-codegen`.** `compile_wasm` builds no
   unit today (the `UnitBuildOptions` sites this design cited were test code
   that has since moved); it selects a plan over a built `CompilationUnit`,
   which the WASM backend reads itself. Moving it would widen the backend's
   internals (`emit_wasm`, the emission modes, the native-add selectors, the
   semantic plan) to `pub` for no dependency gain. `tcl-cli` and `tcl-mcp`
   therefore need only the emitter crate.
2. **Inlining builds no unit either** (the open question): it is an IR-to-IR
   pass that names `tcl_compiler::{expr_ast, expr_parser, var_escape}`. It
   moved to `tcl-compile` as the owner decided, beside its one production
   caller, the compile service.
3. **Step 5 is partial.** `tcl-codegen`'s own tests needed no fixture, so its
   feature edge went without moving any; `tcl-codegen-it` and
   `tcl-compiler-it` keep theirs (item 296).

Done-when status after items 257, 258 and 284. `cargo tree -p tcl-codegen
-e dev --depth 1` shows no `test-support` feature. The normal dependency
tree excludes `tcl-diagnostics` and `tcl-optimiser`. It includes `tcl-unit`
for the WASM emitter and the native planner, and `tcl-binding` for the
remaining binding queries. The warm item 259 analyser edit rebuilt
`tcl-diagnostics` and `tcl-compile` in 5.71 s. The driver's WASM test helpers
retain a diagnostics dev-dependency. Cargo rebuilt zero `tcl-codegen` units.
See [item 659's handover](../../work/name-handling/handover/659/README.md).
