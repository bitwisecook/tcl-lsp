# Item 117: the native model out of the registry

**State, 4 December 2026:** 117a and 117b are both complete. The as-built sections are below, and the handovers are [117a](../../../work/name-handling/handover/117a/README.md) and [117b](../../../work/name-handling/handover/117b/README.md).

Plan item 117, split here into 117a (the native-model crate) and 117b (the
evaluation move). 117a can start at any time and runs beside the registry
split's steps 1–4. 117b follows the compiler split's step 10 (item 255,
`tcl-analysis`). Item 291 (`tcl-vm` after 117) builds on both. The overview
is [splitting tcl-registry](../registry-split-design.md); the registry rule
it must keep is in `AGENTS.md`.

## Problem

### The `native_*` modules

`tcl-registry/src` has 110 top-level `native_*.rs` files and 12 `native_*`
directories, 58,443 lines (`wc -l`, 26 November 2026), of which 6,953 are
tests. They model C Tcl and Jim internals: result protocols, eval objects,
procedure bodies, TclOO method caches, Jim lookup tables and per-release
compile recipes.

They fall into two groups by name and by coupling:

| Group | Entries | Lines | Couples to registry types |
|---|---|---|---|
| compile recipes (`*compilation*`, `*compiler*`, `native_instruction_plan`, `native_bytecode`, `native_lowering`, `native_control_instructions`) | 48 | 32,854 | mostly |
| runtime model (the rest) | 75 | 25,589 | 16 of them |

By file, 34 production files (21,839 lines) name `CommandSpec`,
`CommandRegistry`, `InvocationWords`, `InvocationArguments`, `crate::spec`,
`crate::registry`, `value_transfer` or `resolved_invocation`. The other 88
production files (29,651 lines) name none of them. What they do need from the
core is narrower:

- **`InvocationDialect`.** Fifteen native files add 16 `impl
  InvocationDialect` blocks of protocol selectors (`eval_object_protocol` and
  the like). There are 19 such blocks in all. The type is built only from
  `tcl-dialect` and `tcl-syntax` values (`invocation_words.rs:250`). The VM
  names it 216 times and the runtime 193.
- **Other core modules:** `hooks` (16 references), `representation` (11),
  `mathfunc` (9), `completion` (9), `invocation_words` (8) and a long tail.
- **External crates:** `tcl_dialect` (570), `tcl_syntax` (457), `tcl_lexer`
  (236), `tcl_runtime_api` (80), `tcl_core_types` (68), `tcl_cmd_core` (50).

### Who imports them

Counted with multi-line `use` lists included:

| Crate | Files naming `tcl_registry::native_*` (production) | Of them, compile-recipe modules |
|---|---|---|
| `tcl-vm` | 164 (127), 488 sites | 17 |
| `runtime/rust` | 202 (161) | 51 |
| `tcl-compiler` | 251 (209) | 165 |
| `tcl-codegen` | 65 (41) | 40 |
| `tcl-lsp-core` | 22 (14) | 6 |

The plan's "157 files" for the VM is now 164. The VM also reaches 12 of the
34 coupled modules, `native_procedure` (44 sites) above all.

### The compile vocabulary and the specs

The compile recipes are also spec data. 155 core files outside `native_*`,
128 of them in `commands/`, name the compile vocabulary:

| Type | References |
|---|---|
| `NativeCompilationSpec` | 223 |
| `NativeCompilationGrammar` | 195 |
| `NativeBodyCompilation` | 192 |
| `NativeCompilerImplementationLookup` | 132 |
| `SuccessfulHandlerSpec` | 90 |

The types are the `CommandSpec::native_compilation` field's vocabulary, and
the selectors that walk `InvocationWords` are the algorithm.

### `value_transfer` and `resolved_invocation`

`value_transfer` (21,155 lines) and `resolved_invocation` (13,542 lines plus
`resolved_invocation.rs`'s 1,089) are not one kind of code either:

- **Per-command semantics in specs.** 334 files in `commands/` attach
  per-command semantics objects to their specs. `value_transfer::builtins::STATE_DECIDED`
  is named 354 times, `ROUTE_UNAUTHORED` 217 times, through
  `CommandSpec::semantics` (`spec.rs:702`).
- **Per-command evaluation.** `CommandSemantics` (`value_transfer/mod.rs:199`)
  is a per-command trait with `evaluate`, `transfer` and `structure`.
- **Surface-specific implementations:** `regex.rs`, `selection.rs`,
  `template.rs`, `completion.rs`, `irules.rs` and `tcllib.rs`.
- **Folds through the evaluator.** Three Tcl folds call
  `value_transfer::evaluate_literal` (`literal.rs:300`): `fold_range`,
  `fold_match_versioned` and `fold_regsub_versioned`. It runs a command's own
  `CommandSemantics::evaluate` over literal inputs.
- **Consumers outside the registry:** `tcl-compiler` names `value_transfer`
  in 111 files, and 15 other crates name it in 1–12 each. `resolved_invocation`
  is named in `tcl-compiler` (34 files), `tcl-spec-studio` (4),
  `tcl-lsp-core` (3) and `tcl-spectcl` (2).

### The contract conflict

`project-layout.md` rule 3 says "the registry is data … they do not reach
into compiler internals". `shared-utility-contracts-rust.md` names
`rust/tcl-registry/src/native_*` files as owners in 94 of its rows (223 rows
name `tcl-registry/src`), and `xtask-owner-resolution` checks those rows.

## Design

### 117a: `tcl-native-model`

A crate beside `tcl-runtime-api`:

- **Its dependencies:** `tcl-dialect`, `tcl-syntax`, `tcl-lexer`,
  `tcl-core-types`, `tcl-cmd-core` and `tcl-runtime-api`.
- **It never depends on `tcl-registry`.** `tcl-registry` depends on it.

What moves in:

| From | What | Note |
|---|---|---|
| `invocation_words.rs` | `InvocationDialect`, and every `impl` block whose body needs nothing from the core | The selectors stay methods, now in their defining crate. `InvocationWords` and `InvocationArguments` stay in the core. |
| the 88 uncoupled `native_*` production files | the whole module | Each of their remaining core references (`hooks`, `representation`, `mathfunc`, `completion`) is resolved per module: the referenced item moves down if it is runtime protocol, or the reference inverts if it is spec vocabulary. |
| the 34 coupled files | the runtime-protocol half | Each splits. The types and functions the VM and the runtime call go down, and the selection over specs and words stays in the core, in a module of the same name. `native_procedure`, `native_dictionary`, `native_rmw`, `native_stock_list` and `native_vwait` are the first, because the engines name them most. |
| the compile vocabulary | `NativeCompilationSpec`, `NativeCompilationGrammar`, `NativeBodyCompilation`, `SuccessfulHandlerSpec`, `NativeLowering`, `CellUpdate` and their enums | They are data. A spec holds them, and an engine executes them. |
| `commands::tcl`, after step 2 of the registry split | `NativeJim*`, `InfoOoEnsembleKind`, `info_oo_subcommands`, the typed `ConfigOption` mapping | runtime protocol |

The engines' edges today:

```mermaid
flowchart TB
  vm["tcl-vm"] --> registry["tcl-registry: native_*, InvocationDialect, the compile vocabulary"]
  runtime["runtime/rust"] --> registry
  compiler["tcl-compiler"] --> registry
  codegen["tcl-codegen"] --> registry
  registry --> foundation["tcl-dialect, tcl-syntax, tcl-lexer, tcl-core-types, tcl-cmd-core, tcl-runtime-api"]
```

And after 117a, with the engines' remaining core edges left to item 291:

```mermaid
flowchart TB
  vm["tcl-vm"] --> model["tcl-native-model"]
  runtime["runtime/rust"] --> model
  vm -. "until item 291" .-> registry["tcl-registry: selectors over specs"]
  runtime -. "until item 291" .-> registry
  compiler["tcl-compiler"] --> registry
  codegen["tcl-codegen"] --> registry
  registry --> model
  model --> foundation["tcl-dialect, tcl-syntax, tcl-lexer, tcl-core-types, tcl-cmd-core, tcl-runtime-api"]
  classDef new stroke-width:3px;
  class model new;
```

In the engines' 400-odd sites the change is the path:

**Before:**

```rust
use tcl_registry::InvocationDialect;
```

**After:**

```rust
use tcl_native_model::InvocationDialect;
```

The selection algorithms that read specs and walk `InvocationWords` stay in
the registry core. They are per-command compile knowledge, read through the
specs the registry hands out. Whether they later move up into
`tcl-native-plan` (compiler split step 11, item 256) is that step's decision.

An inventory ledger, `docs/work/name-handling/ownership/native-model.tsv`
(columns `module`, `item`, `destination`), is seeded from the tree and drives
the work list. The `module-layers` gate (item 247) runs over `tcl-registry`
with it, so the back-edges are counted before each move.

### 117b: the evaluation move

The plan's wording, "`value_transfer`/`resolved_invocation` evaluation into
the analysis layer", needs a precise reading, because much of what is called
evaluation there is per-command knowledge. The registry rule keeps that in the
registry, which after the split includes the surface crates. Every item in
both modules is classified into one of three kinds:

| Kind | Test | Destination |
|---|---|---|
| vocabulary | a spec field or the `CommandSemantics` trait's signature names it | registry core |
| per-command | it implements `CommandSemantics` for named commands, or is a static a spec points to | that command's surface crate (`builtins.rs`'s statics by command, `irules.rs` to `tcl-lib-irules`, `tcllib.rs` to each command's tcllib package crate, `regex.rs` with `regsub`) |
| driver | only the analysis layer calls it: the fixpoint over IR facts, the CFG-bound `AnalysisInputs` implementations, publication, lifting, partial answers | `tcl-analysis` (item 255) |

```mermaid
flowchart TB
  item["an item in value_transfer or resolved_invocation"] --> named{"named by a spec field or the CommandSemantics signature?"}
  named -- yes --> vocab["vocabulary: registry core"]
  named -- no --> perCmd{"implements CommandSemantics for named commands, or a static a spec points to?"}
  perCmd -- yes --> surface["per-command: that command's surface crate"]
  perCmd -- no --> driver["driver: tcl-analysis, item 255"]
```

`evaluate_literal` and `LiteralInputs` are vocabulary. They adapt a command's
own semantics to literal words, the folds in `tcl-dialect-tcl` call them, and
a surface crate may not depend on `tcl-analysis` (item 265's surface-leaf
rule). The `ConstValue` domain in `value_transfer/const_ops.rs`, which
`registry-axes`' `constant_owner_verdicts` already names as an owner, goes
with the driver unless the trait signature names it. If the signature does,
it goes to `tcl-values` (item 280) only if `tcl-values` sits below the core;
otherwise it stays in the core.

`resolved_invocation` resolves a call against its spec: its arguments,
options, subcommand and form. That is lookup, and lookup is the core's. Only
the parts that compute over abstract values, which the ledger finds by the
same test, move.

## Decisions

1. **Split 117 at the coupling line, not at the file line.** A module that
   reads specs and serves the engine splits in two. Moving it whole either way
   keeps the VM on the registry or puts spec reading below the registry.
2. **`InvocationDialect` moves down whole.** All its parts are dialect and
   syntax values, and the engines use it more than any other registry type.
   Leaving it in the core would keep the VM on the core for a type that needs
   none of it.
3. **The compile vocabulary goes down; the selectors stay.** Specs and engines
   share the vocabulary, and only the selection reads specs.
4. **The registry rule bounds 117b.** Per-command semantics never move to
   `tcl-analysis`. The plan's done-when changes to say so (see the
   corrections).

## Open questions

1. Can each of the 34 coupled files split without a cycle? Settled by the
   ledger's back-edge count from the native-model rows into core rows reaching
   0.
2. Is `special_vars` (the runtime names it 468 times, the VM 68) runtime
   protocol or spec data? It decides how much of the runtime's registry edge
   item 291 can remove. Settled by classifying its consumers' uses.
3. Does `tcl-values` sit below or above the registry core? It decides where a
   trait-named `ConstValue` lives. Settled by item 280's design.

## Work list

117a:

1. Seed `native-model.tsv`, and run `module-layers` over `tcl-registry`.
2. Create `rust/tcl-native-model`. Move `InvocationDialect` with the `impl`
   blocks that can go, and rewrite its 400-odd engine sites and the core's users in
   the same change.
3. Move the uncoupled modules in dependency order, leaves first:
   `native_numeric_error`, `native_index_lookup`, `native_string_materialization`,
   then their dependants.
4. Split the coupled modules, the five the engines name most first.
5. Move the compile vocabulary types, and rewrite `commands/` and the
   compiler's users.
6. Re-point the 94 manifest rows in `shared-utility-contracts-rust.md` and the
   `xtask` paths that name `native_*` files (`catalogue_callers.rs:124`,
   `owner_resolution/interpreter_consumers.rs:572, 670`).
7. Rewrite `project-layout.md` rule 3 (below). Give `tcl-native-model` a
   `deny.toml` wrappers entry, checked by the crate-layer gate.

117b, after item 255:

1. Seed the three-kind classification of `value_transfer` and
   `resolved_invocation` as ledger rows.
2. Move the per-command implementations into their surface crates (most land
   in `tcl-dialect-tcl`).
3. Move the driver into `tcl-analysis`, and rewrite its 111 `tcl-compiler`
   users, which by then are `tcl-analysis` and `tcl-binding` files.

Rule 3 then reads: the registry core holds the command vocabulary and its
resolution; surface crates hold per-command data and hooks;
`tcl-native-model` holds the interpreter model; none of them depends on a
compiler or analysis crate.

## Verification

- **117a is done when:**
  - `rg 'tcl_registry::native_' rust/tcl-vm runtime/rust` returns zero sites;
  - `rust/tcl-registry/src` holds only the spec-reading halves the ledger
    lists, and each is named in the ledger;
  - `cargo tree -p tcl-native-model` contains no `tcl-registry`;
  - the manifest and rule 3 name `tcl-native-model`, and the crate-layer gate
    checks it.
- **117b is done when** every `value_transfer` and `resolved_invocation`
  ledger row is at its destination, and `rg` finds driver code only in
  `tcl-analysis`.
- **Same answers.** The VM conformance suites and the runtime port's tests,
  the native-compilation tests and the `constants/` rows give the same results
  before and after, by `failset.py compare`.
- **Measured** with item 259's script:

  | Measurement | Expectation |
  |---|---|
  | crates rebuilt by `cargo test -p tcl-vm --no-run` after a registry-core edit | unchanged by 117a alone; item 291 then removes the core edge |
  | the same after a `tcl-native-model` edit | records the new edge's cost |
  | `tcl-registry`'s own compile time | after 117a and the registry split together |
  | VM benchmarks (the `tcl-vm` bench suite) | a pure move must not change them; `InvocationDialect`'s inherent methods stay inlinable in their own crate |

## As built: 117a, first part (27 November 2026)

**Landed.** `rust/tcl-native-model` exists, beside `tcl-runtime-api`. Its
only workspace dependencies are the six foundation crates the design names
(`tcl-test-support` as a dev-dependency), and `cargo xtask crate-layer`
rejects any other edge from it. It holds:

- `invocation_dialect`: `InvocationDialect`, every `impl` block that was in
  `invocation_words.rs`, its policy enums, and `TemplateParseErrors` (from
  `substitution`, because the engines and a dialect selector return it);
- the 47 `native_*` modules whose production code named nothing in the core,
  plus `logical_core_simulation`, moved whole with their unit tests, their
  `tests/data` fixtures and the Jim namespace helper bodies;
- the runtime-protocol halves of `source_file`, `native_ensemble`,
  `native_command_literal` and the clock bootstrap selectors
  (`native_clock`), in modules of the same name, with the selection over
  words and specs left in the core.

The engines' `tcl_registry::native_` sites fall from 1,120 to 496 (169
files). [`native-model.tsv`](../../../work/name-handling/ownership/native-model.tsv)
lists every module and split item with its destination; 62 rows are
`pending`.

**Departures from the design.**

1. *Extension traits.* Sixteen core modules carry `impl InvocationDialect`
   selectors over types that stay in the core (`native_dictionary`,
   `native_package`, `native_rmw`, `special_vars`, `completion` and others).
   They are extension traits in those modules, as the orphan-rule risk
   foresaw, named in the ledger. A caller imports the trait. Moving each
   selector down with its types is the remaining split work.
2. *Inversions.* `catch_positional_arity` returns `Arity` and
   `NativeVariableTraceProtocol::callback_compilation` returns
   `NativeCompilationContext`, both spec vocabulary still in the core. They
   are free functions in the core: `catch_invocation::catch_positional_arity`
   and `native_compilation::trace_callback_compilation`.
3. *No `deny.toml` wrappers entry.* A wrappers layer marks an analysis layer
   that consumers enter through listed crates; making the native model one
   turned `tcl-pkg`'s existing dev-dependency on the registry into an upward
   dev-edge in `module-layers`. The contract that matters, that the crate
   never depends on the registry, is the crate-layer gate's foundation-owner
   check instead.
4. *Shared Jim bodies.* `native_jim_lookup` and the core's
   `native_scripted_distribution` both read the `namespace info` and
   `namespace ensemble` bodies. The bodies moved with `native_jim_lookup`,
   which exports them as `JIM_NAMESPACE_INFO_BODY` and
   `JIM_NAMESPACE_ENSEMBLE_BODY`; the dictionary and ensemble bodies stay in
   the registry's `native_scripts`.

**Tests.** The moved modules' 105 unit tests run in `tcl-native-model`.
They resolve profiles from the compiled environment catalogue through a
`cfg(test)` module that mirrors the registry ingress's profile choice.
Two tests asserted registry behaviour through a native module (the `array
default` compile recipe and Jim command admission); they moved to the
registry's `it_4` harness, rewritten against its public API. The
`InvocationDialect` tests in `invocation_words/tests.rs` moved with the
type. No assertion was dropped. The registry failset (lib and every
integration harness) and the `tcl-vm` and `runtime/rust` failsets match
their baselines; the `tcl-codegen`, `tcl-compiler`, `tcl-lsp-core` and
`tcl-spectcl` failsets did not run (disk exhaustion, then the owner's
minimal-check direction for the split), and wait for the end-of-stage pass.

**Rebuild cost.** From `Cargo.lock`, every dependency kind:

| Edit | local packages rebuilt |
|---|---|
| `tcl-registry` (before and after) | 39 |
| `tcl-native-model` | 40: itself and the registry's cone |

An edit to the native model still rebuilds everything the registry does,
as the design expects: the engines and the compiler keep their registry
edge until item 291. `cargo check -p tcl-registry --lib`, warm dev target,
after touching one file: 12.4 s for a registry edit, 14.9 s for a native-model
edit (2.5 s of it the new crate).

**Open.** The done-when is not met: 496 engine sites remain, almost all in
the compile recipes (`native_compilation` and the 40 modules that read
it, the compile vocabulary of work-list step 5) and the coupled modules the
engines name most (`native_procedure`, `native_package`,
`native_scripted_distribution`, `native_dictionary`, `native_rmw`).

## As built: 117a, second part (2 December 2026)

**Landed.** The engines' `tcl_registry::native_` lines fall from 535 to 103. The first part's 496 was counted before item 264's surface moves; 535 is the recount at `5d1d52f97e`. `cargo tree -p tcl-native-model -e all` names neither `tcl-registry` nor `tcl-catalogue`. Into the model:

- **Whole modules:** `native_event`, `native_jim_exists`, `native_compiler_words`, `native_compiler_word_projection`, `native_package`, `native_scripted_distribution` (with the Jim dictionary and ensemble bodies and `dictionary_scope`'s scripted wrappers), sixteen compile recipes (control, error, info exists, introspection, list index, list operations, mathop, namespace string, namespace binding, namespace upvar, return, switch, unset, array, each, dict each), and `InvocationWord`/`InvocationWordKind` as `invocation_word`.
- **Runtime halves:** `native_vwait`, `native_list_assignment`, `native_tcloo_bootstrap` (with `DefinitionReceiver`), `native_jim_info`, `native_tcloo_info`, `native_channel_options` and `native_exec_options` (the typed `ConfigOption`/`ExecSwitch` mappings), `native_procedure`, `native_rmw`, `native_stock_list` and `native_dictionary`. The selectors over compiler words that the first part left in `native_ensemble` and `native_command_literal` now join their protocol halves.
- **The plain compile vocabulary** (`native_compilation`): modes, frames, guards, contexts, failures, the append, array and body enums, the compiled-body traversal, expression compilation and `NativeCompilerImplementationLookup`.

**Departures from the design.**

1. *Extension traits folded.* Every extension trait whose types moved (`NativeEventDialect`, `JimExistsDialect`, `ListAssignmentDialect`, `NativePackageDialect`, `ScriptedHelperDialect`, `LegacyIncrementDialect`, `NativeRmwDialect`, `ObjectLengthDialect`, `NativeDictionaryDialect`) is now inherent `InvocationDialect` methods.
2. *Core re-exports.* A moved module stays reachable at its core path, through `pub use tcl_native_model::native_x;` or a split core half's glob. The surface crates and the compiler are therefore unchanged while item 264 lands. Repointing them, and dropping the re-exports, follows item 264.
3. *Readers of core types stay as core extension traits:* `NativeVwaitDialect::source_roles`, `NativeClassFactoryGrammar`, `NativeProcedureDefinitionGrammar`, `NativeIncrementAmountEmbedding` and `NativeStockListCompletion`.
4. *Spec readers through the crate root.* The engines reach the installed-spec readers that stay in the core (Jim info's member table, `info_oo_subcommands`, the `fconfigure` and `exec` option resolvers) through the crate root until item 291, as they already reached `JimTryDialect`.
5. *`NativeCompilationSpec`, `NativeCompilationGrammar` and `NativeCompilationSelection` stayed in the core in this part.* They name `SemanticOperationId` and `Arity`, so moving them means moving those types (and `IntrinsicId` and the typed hook IDs) below the core. That was an owner decision, [answered on 2 December 2026](#owner-decision-the-vocabulary-moves-down-2-december-2026) (and recorded in [the handover](../../../work/name-handling/handover/117a/README.md#owner-decision-2-december-2026)). The remaining 103 engine lines are the recipes that read these types, plus `native_expression_program`, which reads `mathfunc`.

**Tests.** No test was deleted. Unit tests moved with their modules: the model runs 181 and the registry lib 780. Tests that read core types stayed in the core halves. `tcl-vm-it` fails the same 56 tests at base and at head.

**Open.** The first done-when check is not met: 103 lines remain. The handover lists them by blocker.

## Owner decision: the vocabulary moves down (2 December 2026)

`SemanticOperationId`, `IntrinsicId` (with `IntrinsicFamily` and `intrinsic_table_hash`), `Arity` and `ArityCount`, and the typed hook IDs `LoweringHookId`, `CodegenHookId` and `InlineCodegenHookId` move into `tcl-native-model`, as its `semantic_operation`, `intrinsic`, `arity` and `hooks` modules. `tcl-registry` re-exports each at its old path (`crate::hooks`, `crate::intrinsic`, `crate::semantic_operation`, `crate::arity` and the crate root), so specs, surface crates and the compiler are unchanged. `ArityWindow` stays in the core, because it names `Lifecycle`, and so do `AnalyserHookId` and `ReturnTypeHookId`, which the engines never read. `AGENTS.md`'s registry rule names the new owner and the re-export. This answers the handover's open choice with its option 1, and unblocks moving the three compile types.

## As built: 117a, third part (2 December 2026)

**Landed. 117a is complete.** `rg 'tcl_registry::native_' rust/tcl-vm runtime/rust` returns zero lines (103 at the start of this part), and `cargo tree -p tcl-native-model -e all` names neither `tcl-registry` nor `tcl-catalogue`. The part ran as three packages after the owner decision above:

- **The identifiers** (`01a811a25c`): `semantic_operation`, `intrinsic`, `arity` (`Arity`, `ArityCount`) and `hooks` (the three typed hook IDs and the `source_catalogue_enum` macro) moved down. The model gained a `sha2` dependency for the intrinsic table hash.
- **The compile spec** (`a954616c8f`): `NativeCompilationSpec`, `NativeCompilationGrammar`, `NativeCompilationSelection`, `SuccessfulHandlerSpec` and their data methods joined the model's `native_compilation`. `NativeCompilationSpec::select` is generic over a new model trait, `NativeCompilationWords`, which the core implements for `InvocationWords`, so callers that name `select` need no import. The selectors that read specs or the core's word view stay in the core as public traits (`NativeCompiledBodySelection`, `NativeCompilerNameEffectSelection`, `NativeSuccessfulHandlerSelection`, `NativeWordSelection`, `NativeOperandSelection`, `NativeDictionarySelection`, `NativeScalarCompiledConstant`), re-exported at the crate root and in `tcl_registry::prelude`. `NativeDictionaryCommand` moved to the model's `native_dictionary`. The dictionary, dictionary scope, string operand, string trim and TclOO compile recipes moved whole; the scalar, string, string-is and instruction-plan modules split.
- **The remaining recipes** (`7fb2b7e34b`): upvar (with the two level-word helpers from `variable_and_list_grammars`), TclOO registration (with `ObjectDispatchLayer`, which `state_transition` re-exports), coroutine, control instructions, try, list replace, regexp and `native_expression_program` moved whole; string range, insert, replace and map joined their model halves.

**`mathfunc`, as the design specifies.** `native_expression_program` read `mathfunc` for dispatch only. `NativeMathFunctionDispatch`, `native_function_dispatch`, `jim_fixed_math_function_names` and `native_math_protocol` are pure dialect selection, so they moved to a new model module, `native_mathfunc`, and the core's `mathfunc` re-exports them; the function table stays in the core. `authored_math_functions::provider` moved with the expression program as `authored_math_function_provider`, because `expression_program_emission_for_policy` needs it, and the core re-exports it under its old name.

**Departures from the design.**

1. *Instruction planning stays in the core.* `native_instruction_plan` dispatches on every recipe and reads the spec, `substitution` and the core's selections, so the plan function, `NativeInstructionPlan` and `original_dictionary_preparations` stay. The instruction data types the engines read (argument-list steps, uplevel, concat, format, named-invocation and append instructions) moved to the model's half. The engines call the plan through a new core trait, `NativeInstructionPlanning::instruction_plan`, at the crate root.
2. *Spec readers that stay in the core* (`native_selected_worker`, `native_format_compilation`, `native_string_is_compilation`'s selection, `native_try`, `native_result`, `native_lowering`, `native_numeric_conversion`) each have a `tcl-registry` row in the ledger with the reason. Only the compiler names the last three.
3. *Tests that select through a core trait stay in the core*, as `native_coroutine_compilation_tests`, `native_string_map_compilation_tests` and `native_string_range_compilation_tests`, and the dictionary-scope shared-receipt test in `native_dictionary`'s compiler tests. No test was deleted: the model runs 258 unit tests and the registry lib 696, which is 954, as before the part.
4. *A release-table pin.* `native_tcloo_registration`'s `DEFINITIONS` table is a release fact. The `release-table` gate exempts `tcl-registry`, but not the model, so the moved table has a pin row in `release-tables.tsv`.
5. *Some public items.* Items that a moved module and the core both read became `pub` with documentation (the regexp option and pattern helpers, `native_control_body`, `visit_body`, the string-map selectors, `authored_source_policy` and `intrinsic::from_descriptors`). No item became public only for a test.

**Steps 6 and 7.** The ledger has no `pending` row. The shared-utility manifest names the model's file wherever an owner moved, and `xtask-owner-resolution` finds every entry point that this work moved. The `xtask` paths the work list names (`catalogue_callers.rs:124`, `owner_resolution/interpreter_consumers.rs:572` and `670`) already name files that exist: `native_argument_role_hook` and `native_instruction_plan` stay in the core, and `native_string_materialization` moved in the first part. `project-layout.md`'s rule (now rule 4, "The registry is data, over the interpreter model") names `tcl-native-model`, and `cargo xtask crate-layer` checks its foundation owners (OK, 7 protected crates).

**Item 291 debt.** The engines reach these core spec readers through the crate root: `NativeInstructionPlan`, `NativeInstructionPlanning`, `original_dictionary_preparations`, `compile_original_selected_worker_path` and the `OriginalSelectedWorker*` types; the selection traits listed above; and, from the second part, `JimInfoDialect`, `NativeJimInfoProtocol`/`Dispatch`/`Report`, `info_oo_subcommands`, `resolve_fconfigure_option`, `resolve_exec_switch`, `NativeProcedureDefinitionGrammar` and `select_procedure_header`. Item 291 removes the engines' core edge, so it owes a way to hand them these answers without naming the core.

## As built: 117b (4 December 2026)

**Landed.** The driver's items (`evaluate_lifted`, `finite_inputs`, `validate_outcome`, `LiftedAnswer`, `PinnedInputs`) are defined only in `tcl_analysis::value_transfer` (`lift.rs`). Per-command semantics are in `tcl_dialect_tcl::value_transfer`, `tcl-lib-tk`, `tcl-lib-thread` and `tcl-lib-irules`. The trait and its vocabulary stay in the registry core. The ledger is [`native-model-117b.tsv`](../../../work/name-handling/ownership/native-model-117b.tsv), and every row is at its destination.

- **Driver** (`4f8a349f63`): `lift.rs` and `validate_outcome` moved to `tcl-analysis`. Item 255 had already moved the fixpoint, the `AnalysisInputs` implementations and the partial answers.
- **Per-command** (`69a42e0b91`): `body`, `template`, `keyed_update`, `list_update`, `destructure`, `regex` and `selection` moved whole to `tcl-dialect-tcl`. So did the Tcl statics from `builtins`, `completion`, `iteration`, `scope_alias`, `unbind` and `cell_write`. `TK_OPTION_MENU`, `THREAD_RESULT` and `SHAREDVAR` moved to their library crates.
- **Vocabulary** (`32083d5e07`): `reference_body::derive` takes a `CommandLookup` from its caller, as the test-partition note below decides.
- **Gate.** `project-layout.md` rule 4 and the manifest's `tcl-registry` section name `tcl_analysis::value_transfer` as the driver owner. `cargo xtask crate-layer` (`layering/value_driver.rs`) rejects a definition of a driver item in any other crate and checks that both documents name the owner.

**Departures from the design.**

1. *`path` stays in the core for now.* `tcl-compiler`'s `auto_path_eval` names `FILE_JOIN` and `FILE_DIRNAME`, and a generic crate may not depend on a surface. Item 641 moves the statics once the compiler reads them through the spec.
2. *The pack-available direct evaluators stay* (`LIST_OF_ARGS`, `LIST_LENGTH`, `SPLIT`, `FORMAT_TEMPLATE`, `BINARY_FORMAT`). The core's `pack_direct_evaluator` and `native_format_compilation` name them, so by the widened test they are vocabulary. `ExpressionRoute`/`BPF_EXPR` stay because `tcl-analysis` builds the route by language.
3. *Semantics types shared by several surfaces stay in the core* (`ScopeAliasSemantics`, `Base32Semantics`, `NoRouteSemantics`, `MayWriteSemantics`). Only the statics moved.
4. *The loader passes the default registry as `reference_body`'s lookup*, because the pack loader holds no `SurfaceSet`. The lookup is a parameter, so item 642 changes only the callers.
5. *`resolved_invocation` stays whole in the core.* No part of it computes over abstract values.
6. *Public items.* Moved production modules call these core items, so they became `pub` with documentation: the `publication` module, `ConstValue::as_bytes`, `ConstOps::logical_append`, `builtins::run_core`, `CellWriteSemantics::type_of` and `patterns::resolve_available_option_prefix_with`. The new public items are `IterationSemantics::{over_lists, counted, conditional}`, `completion::decode_return_in_context` and `CommandLookup`. No item became public for a test. The one test that read a test-only helper (`LiteralInputs::with_dynamic`) moved to `tcl-registry-it` and uses the public `TestInputs`.

## Risks

- **Orphan rules.** A selector written as an inherent `impl
  InvocationDialect` in a module that stays in the core cannot remain inherent.
  It becomes a free function or an extension trait in the core. The two
  blocks in `source_file.rs` (lines 127 and 232) are known cases, and the
  ledger lists any native block that turns out the same.
- **Moving under a moving tree.** 117a touches the VM, the runtime and the
  compiler at once, while item 90's extractions rewrite the compiler. Do 117a's
  `InvocationDialect` move before item 90's step 3 (`tcl-names`), or after its
  step 8, never during a compiler extraction.
- **The manifest's checks.** The `owner-resolution` gate parses each row's
  paths. A path re-pointed in the manifest but not in the tree fails it, which
  is the intended check.

## Corrections to the plan

- **Item 117's VM count.** "157 files" is now 164 (127 production), with
  488 sites.
- **Item 117's done-when.** "`rg` finds `value_transfer` and
  `resolved_invocation` evaluation only in the analysis layer" should read:
  "… finds their analysis driver only in `tcl-analysis`; per-command
  semantics live in the surface crates and the trait in the registry core."
- **The overview's 61k.** The overview's 61k counts every file with `native`
  in its path (61,398 lines), including `pack_hooks/native_catalogues.rs` and
  `registry/native_registration.rs` (2,955 lines between them and the other
  such files outside `native_*`). The `native_*` modules themselves are 58.4k,
  which is the plan's figure.

## Review fixes (26 November 2026, deep review)

- **W11:** `tcllib.rs`'s statics go to each command's tcllib package crate, not one `tcl-lib-tcllib`.

## Note: 117b test-partition decisions (1 December 2026)

Recorded in [the split-test decisions](../../../work/name-handling/ownership/split-tests/decisions.md), sections 1 and 2:

- **Vocabulary test widened.** An item is vocabulary, and stays in the core, if a spec field or the `CommandSemantics` signature names it, *or* if per-command semantics or a spec static calls it. That is the reason already given for `evaluate_literal`. So `ConstOps`, `ConstValue` and their closure (`AnalysisContext`, `Budget`, the decline reasons), `partial.rs`'s projections and the `IterationSemantics` operations stay in the core. The `FOREACH`/`LMAP`/`FOR`/`WHILE` statics are per-command.
- **Open question 3 settled.** 04-tcl-values puts `tcl-values` above the core, so a trait-named `ConstValue` stays in the core.
- **`reference_body` is core vocabulary, not driver.** The SpecTcl loader and Spec Studio call it at load time, and it produces a declaration. Its two `cache::default_registry()` reads become a lookup the caller passes in, from the loader's `SurfaceSet`.
