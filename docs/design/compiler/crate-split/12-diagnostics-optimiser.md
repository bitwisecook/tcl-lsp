# Step 12: extract tcl-diagnostics and tcl-optimiser, and place irules_checks

Part of [splitting tcl-compiler](../crate-split-design.md). Plan items 257
(`tcl-diagnostics` alone), 284 (`tcl-optimiser`) and 285 (where
`irules_checks` belongs), in that order. Builds on
[step 11](11-tcl-native-plan.md). [Step 13](13-unit-and-db.md) builds on it.

**Decision for item 285:** `irules_checks` and the analyser's
`irules_event_checks` move to `tcl-irules`. They plug in through two rule
interfaces that `tcl-diagnostics` defines, and the entry points register them.

**State, 5 December 2026: item 257 built.** `rust/tcl-diagnostics` holds
the analyser, `compiler_checks`, `auto_path_eval` and the analyser's helper
modules, and defines the rule interfaces (`tcl_diagnostics::rules`). The analyser now builds and reads units through `tcl-unit` (items 258 and 661).
`irules_event_checks` moved with the analyser until item 285. See *As built*
below.

**State, 5 December 2026: item 284 built.** `rust/tcl-optimiser` holds the
optimiser, `increment_rewrite` and `read_schedule`, and reads built units through
`tcl-unit` (items 258 and 662). `method_barrier` and
the elimination scans (`source_reads`) stay in the unit crate, and the
literal-number classifiers are `tcl_analysis::literal_numbers`. It does not
depend on `tcl-diagnostics`. See *As built* below.

**State, 5 December 2026: item 285 in progress.** The domain modules
`irules_checks`, `irules_event_checks` and the resolved-cell checks live in
`tcl-irules`. Hosts register `tcl_irules::rules()` on their configured analyser
or construct the registered analyser through `tcl_irules::analyser`.
The site rule gets source and binding facts from `SiteContext`. The walk
retains a document-local memo and per-rule suppression for nested bodies.
The unit rule checks resolved cells using the same source generation as the
walk and contributes compiler findings with library payloads. The CLI and
both LSP database check paths append those findings to the generic report.
The LSP database composes domain diagnostics at layer 8. The layer 7 IDE
diagnostic adapter projects the library payload without linking the domain crate.
See the [handover](../../../work/name-handling/handover/285/README.md) for
verification status.

## Problem

Measured as in step 7, 26 November 2026:

| Module | Production lines |
|---|---|
| `analyser` | 104,438 (of which `irules_event_checks.rs` is 1,239) |
| `optimiser` | 20,488 |
| `irules_checks` | 3,786 |
| `compiler_checks` | 1,230 |

The analyser is the busiest area, with 92k test lines. Today an analyser edit
rebuilds all of `tcl-compiler` and 9 crates above it.

**The analyser sits above the unit, not below it.**

- `analyser` → `compilation_unit` is 175 references (`FunctionUnit` 121,
  `CompilationUnit` 45). The analyser builds the unit at
  `analyser/diagnostics.rs:481` and its rules read the records.
- `compilation_unit` → `analyser` is 40, and is all vocabulary:
  `ResolvedAnalysisInput` 29 (two of them `ResolvedAnalysisInput::new`) and
  `OriginalAnalyserSourceSettings` 6, which go to `tcl-model` in step 5, plus
  doc links.

**The analyser and the optimiser name each other.**

| Edge | Refs | What crosses |
|---|---|---|
| `analyser` → `optimiser` | 8 | `elimination::scan_scope_aliases_with_metadata_context`, `scan_global_scope_aliases_*`, `scan_module_traced_globals_*`, `collect_textual_var_references`, `collect_rmw_hidden_reads` (`analyser/diagnostics.rs:615–1273`, `dead_stores.rs:285`), `helpers::expr_simplify::eq_ne_compares_as_strings` |
| `optimiser` → `analyser` | 12 | `ResolvedAnalysisInput` 6, `script_encoding` 3, `writes_externally_read_special_variable` 2, `document_declared_surface` 1 |

**Lower modules call the optimiser.**

- `sccp/original_value_facts/existence_branches.rs:648` and
  `shimmer/thunking.rs:604` call `elimination::scan_scope_aliases_*`.
- `unit_scope/extra_scan_contexts.rs:191` calls `method_barrier::compute`.
- `body_analysis_capsule.rs:333` calls `optimise_unit_raw_report`, and
  `compilation_unit` uses the capsule 6 times.
- The `MAX_OPTIMISER_WALK_DEPTH` constant is read from 11 places (steps 7
  and 9).

**iRules checks are spread across the analyser.**

| Edge | Refs (files) | What crosses |
|---|---|---|
| `analyser` → `irules_checks` | 39 (24) | `FixSafety::RequiresReview` 28, `BehaviourHardening` 6, `SemanticsEquivalent`, `CodeFix`, `is_unnormalised_getter`, `format_message` |
| `compiler_checks` → `irules_checks` | 9 | `IrulesCheckPayload` as a variant of the check payload (`compiler_checks/payload.rs:86`), and the finders (`find_hoistable_set_warnings`, `find_generic_static_name_warnings`, `find_conditional_collection_source_pairing_advice`, …) |
| `taint` → `irules_checks` | 2 | |
| `irules_checks` → lower modules | | `ir` 40, `registry_invocation` 28, `compilation_unit` 10, `execution_region` 7, `place_bridge` 6, `var_resolve` 4, `sccp` 3 |

`analyser/irules_event_checks.rs` holds IRULE1002–6001. It runs per command
inside the analyser's walk (`commands/site_diagnostics.rs:381`) and reads the
enclosing `when` event. There are 19 `is_irules()` checks in `tcl-compiler`.

[Dialects and libraries](../../registry/dialects-and-libraries.md#consumers)
says `irules_checks` "belongs to the iRules library side". That cannot be
`tcl-lib-irules`, the registry data crate below the compiler, because the
checks read IR, binding and the unit. The library's code side is the domain
crate `tcl-irules`. It already depends on `tcl-compiler`, naming
`registry_invocation` 16 times, `analyser` 8, `source_graph` 6, `segmenter`
4 and `realm` 2.

## Design

### tcl-diagnostics (item 257)

`rust/tcl-diagnostics` takes:

- `analyser` without `irules_event_checks`;
- `compiler_checks`;
- `AnalysisResult` and its report capture (`analyser/authenticated_report.rs`);
- the `BodyReport` implementation ([step 7](07-binding-fixpoint.md));
- from `source_graph`, the `AnalysisResult` queries (`current_analysis`);
- `auto_path_eval`, whose `PathConstantAssignments` is an `AnalysisResult`
  field and which reads `AnalysisResult` (`path_constants/original.rs`).

It depends on `tcl-unit` and everything below it, and later on
`tcl-semantic` (item 85, rank 10, between `tcl-unit` and this crate,
decision D-C), so `tcl-diagnostics` is rank 11 and `tcl-db` 12. Its public
surface is `Analyser`, `AnalysisResult`, `Diagnostic` and the code types
(from `tcl-model`), and `compiler_checks::run`. `AnalysisResult` projects
into `tcl-model`'s `DocumentFacts`, which is all a feature crate reads
([step 5](05-tcl-model.md#276-the-result-and-side-effect-records)); this
step moves the type as it is and adds no projection.

The crates at ranks 10 and 11 and the domain crate above them, after this step (each
arrow points at the crate depended on). The analyser and the optimiser no
longer name each other:

```mermaid
flowchart TB
  entry["tcl-lsp-server, tcl-mcp, CLI: build the RuleSet"]
  irules["tcl-irules: irules_checks, irules_event_checks"]
  diagnostics["tcl-diagnostics: analyser, compiler_checks, rules traits"]
  optimiser["tcl-optimiser"]
  unit["tcl-unit: elimination scans, method_barrier, capsule data"]
  model["tcl-model: FixSafety, CodeFix, HostEventContext, LibraryCheckPayload"]
  entry --> irules
  entry --> diagnostics
  entry --> optimiser
  irules --> diagnostics
  irules --> unit
  diagnostics --> unit
  optimiser --> unit
  unit --> model
```

The analyser's 8 references into the optimiser move down. The elimination
scans and `eq_ne_compares_as_strings` are IR and unit facts, so they go to
`tcl-unit` (or to `tcl-analysis` where they take no unit); SCCP and shimmer
call them there too. Then neither crate names the other.

### tcl-optimiser (item 284)

`rust/tcl-optimiser` takes `optimiser`. It does not take
`semantic_optimisation`, which goes to `tcl-model` (step 11). It depends on
`tcl-unit` and below, and it does not depend on `tcl-diagnostics`. Its 12
references into the analyser are cleared like this:

- `ResolvedAnalysisInput` and `script_encoding` come from `tcl-model`.
- `writes_externally_read_special_variable` and `document_declared_surface`
  are source facts. They go to `tcl-binding`.

The lower modules' calls into the optimiser:

| Call | Move |
|---|---|
| `elimination::scan_*` from SCCP and shimmer | down, with the analyser's (above) |
| `method_barrier::compute` from `unit_scope` | `method_barrier` moves to `tcl-unit` |
| `optimise_unit_raw_report` from `body_analysis_capsule` | the capsule's data and lowering carry stay in `tcl-unit`; `optimiser_report(&capsule)` becomes a `tcl-optimiser` function |
| `MAX_OPTIMISER_WALK_DEPTH` | beside the `depth_guard` limits in `tcl-source` |

The consumers rewritten are the ones in item 284's "done when":

- `tcl-spec-hooks`, `tcl-engine-tclvm`, `tcl-spectcl` (5 files) and the CLI
  (4);
- `tcl-lsp-core` (9), `tcl-lsp-db` (7), `tcl-lsp-server` (5),
  `tcl-explorer` (4), `xtask` (3), `tcl-codegen` (3) and `tcl-mcp` (1).

### iRules rules in tcl-irules (item 285)

`tcl-diagnostics` defines the two shapes of rule that exist today:

```rust
// tcl_diagnostics::rules
pub trait UnitRule: Send + Sync {
    fn id(&self) -> RuleSetId;
    fn applies(&self, env: &ResolvedEnvironment) -> bool;     // "iRules library present"
    fn check(&self, unit: &CompilationUnit, registry: &CommandRegistry,
             out: &mut Vec<Diagnostic>);                  // tcl_model::Diagnostic (277), as SiteRule
}
pub trait SiteRule: Send + Sync {
    fn applies(&self, env: &ResolvedEnvironment) -> bool;
    fn check_site(&self, site: &SiteContext<'_>, out: &mut Vec<Diagnostic>);   // tcl_model::Diagnostic
}
pub struct SiteContext<'a> {
    pub command: &'a str, pub args: &'a [String], pub tokens: &'a [Token],
    pub scope_path: &'a str, pub enclosing: Option<&'a HostEventContext>,
    pub registry: &'a CommandRegistry,
}
pub struct RuleSet { pub unit: Vec<Box<dyn UnitRule>>, pub site: Vec<Box<dyn SiteRule>> }
impl Analyser { pub fn with_rules(self, rules: Arc<RuleSet>) -> Self; }
```

- **The vocabulary moves down.** `FixSafety` and `CodeFix` go to
  `tcl-model` (step 5 already moves them). This clears 37 of the analyser's 39 references (the other 2
  are in `irules_event_checks`, which moves), and they are diagnostic
  vocabulary, not iRules.
- **The payload becomes a library payload.**
  `CompilerCheckPayload::Irules(IrulesCheckPayload)` becomes
  `Library(LibraryCheckPayload)`:
  ```rust
  pub struct LibraryCheckPayload { pub library: LibraryId, pub kind: &'static str,
                                   pub data: serde_json::Value }
  ```
  `tcl-irules` builds it, and `tcl-lsp-core/check_payload.rs` and
  `tcl-explorer/serialise/irules.rs` decode it through `tcl-irules`'s typed
  view (`IrulesCheckPayload::try_from(&LibraryCheckPayload)`). The MCP and
  LSP wire shapes stay byte-identical, which the golden diffs check.
- **The event context.** `when`-event tracking (`Analyser::current_event`)
  becomes `HostEventContext`, a generic "enclosing host event" record in
  `tcl-model` that the analyser fills from the registry's event descriptors.
- **Registration.** `tcl-lsp-server`, `tcl-mcp` and the CLI build one
  `RuleSet` per resolved environment and pass it to the analyser. This
  matches [item 289](../../../work/name-handling/plan.md): domain crates
  contribute rules through interfaces that the entry points register.

How the rules reach the analyser:

```mermaid
sequenceDiagram
  participant Entry as entry point
  participant Irules as tcl-irules
  participant Analyser as tcl-diagnostics Analyser
  Entry->>Irules: rules for this resolved environment
  Irules-->>Entry: RuleSet: unit and site rules
  Entry->>Analyser: with_rules(Arc RuleSet)
  loop each command in the walk
    Analyser->>Irules: SiteRule::check_site(site)
    Irules-->>Analyser: Diagnostic list
  end
  Analyser->>Irules: UnitRule::check(unit, registry)
  Irules-->>Analyser: Diagnostic list
```

- **Gating.** The `is_irules()` checks inside the moved code become `applies`
  (item 304's environment query).
- **What moves to `tcl-irules`:**
  - `irules_checks`, all 3,786 lines;
  - `analyser/irules_event_checks.rs` (1,239 lines) and its tests (1,283);
  - `taint`'s 2 references, which become a `UnitRule` contribution or a
    taint-source descriptor in the registry, whichever the 2 sites are.

`tcl-irules` then depends on `tcl-diagnostics` (for the traits) and on
`tcl-unit`. `tcl-diagnostics` names no iRules-only module (item 285's "done
when"). The eBPF rules follow the same shape from a `bpf-tcl-rules` crate
over `tcl-diagnostics` and `bpf-tcl-ir` (item 464): `bpf-tcl-ir` itself
stops at `tcl-lowering` and cannot implement traits that live above
`tcl-unit` (integration C31).

The IRULE4001 pair from `irules_event_checks/tests.rs`, which the risks
section's per-entry-point test can reuse:

**Before:**

```tcl
when HTTP_REQUEST {
    set static::c 1
}
# the analyser reports IRULE4001: a write to a static:: variable outside RULE_INIT
```

**After:**

```tcl
when RULE_INIT {
    set static::c 1
}
# no IRULE4001
```

**Result before:**

```text
$ ./target/debug/tcl diag --dialect f5-irules before.irul
no diagnostics
diagnostics=0 across 1 input(s)
```

**Result after:**

```text
$ ./target/debug/tcl diag --dialect f5-irules after.irul
no diagnostics
diagnostics=0 across 1 input(s)
```

The pair holds in the analyser's tests (`irule4001_fires_for_static_write_outside_rule_init`,
`irule4001_suppressed_in_rule_init`), which call `Analyser::analyse` directly.
The CLI does not report IRULE4001 on either file today, though it does report
other iRules checks (IRULE5001 on an ungated `log`). The risks section's
per-entry-point test would catch this gap.

### Open questions

- **The cost of the `SiteRule` call per command.** It is one virtual call per
  site per registered rule set. Settle it with release analysis latency on an
  iRules-heavy subset of the corpus, before and after. If it costs more than
  1%, pass the rule set as a generic parameter.
- **`analyser/diagnostics/dataflow/irules_cells.rs` (486 lines).** It emits
  IRULE4001, IRULE4003, IRULE4005 and IRULE6001 from the analyser's dataflow
  pass over resolved cells, not from `irules_event_checks.rs`, and the move
  list above does not name it. 285's done-when ("no iRules-only module")
  needs it moved too. It reads cells, not a site, so it fits neither rule
  shape as written. Settle it with the ledger: either `UnitRule` gains the
  resolved cells, or a third rule shape is added.
- **Other dialect rule groups.** Check `tk_checks.rs` and the Jim-only rules
  with `rg 'is_jim|tk' analyser`. They follow the same pattern if they read
  only their library's presence. They are not part of this step.

## Work list

1. Move the vocabulary down (`FixSafety` and `CodeFix` if step 5 has not): `HostEventContext` and
   `LibraryCheckPayload` to `tcl-model`; the elimination scans to
   `tcl-unit`/`tcl-analysis`; `method_barrier` and the capsule's data part to
   `tcl-unit`; the two source facts to `tcl-binding`.
2. Item 257: create `rust/tcl-diagnostics` with the modules above, including
   `auto_path_eval` and the `AnalysisResult` half of `source_graph`.
3. Item 284: create `rust/tcl-optimiser`, including `optimiser_report`.
4. Item 285: add `rules`. Move `irules_checks` and `irules_event_checks` to
   `tcl-irules` as one `RuleSet` contribution, and register it in the three
   entry points.
5. Rewrite the consumers, add `deny.toml` `wrappers` for both new crates, and
   re-root `diag-emission`, `registry-axes` and `owner-resolution`.

## Verification

- `rust/tcl-diagnostics` builds. After an analyser edit, the failset logs show
  only `tcl-diagnostics` and the crates above it rebuilt (item 257). Today
  that is 9 crates and 2–6 minutes.
- `rust/tcl-optimiser` builds, and the five named consumers use it (item
  284). The optimiser's rewrite-safety rows (item 244) are unchanged.
- The `irules_checks` and IRULE tests pass from `tcl-irules`, and
  `rg 'irules' rust/tcl-diagnostics/src` finds no iRules-only module (item
  285). The golden diffs of LSP, CLI and MCP output are byte-identical.
- Measured:
  - each crate's cone;
  - the crates rebuilt after an analyser edit and after an optimiser edit
    (each must not rebuild the other);
  - release analysis latency, cold and after a one-line edit, on the full
    corpus and the iRules subset.

## Risks

- **Rule registration is easy to forget.** A consumer that builds an
  `Analyser` without a `RuleSet` silently loses the iRules diagnostics. Make
  `Analyser::new` take the rule set from the resolved environment's
  catalogue entry, and add a test per entry point that IRULE4001 fires.
- **Item 243 is in progress** on `variable_bindings` and the hosted entry, and
  touches IRULE4002. Land it before step 4 above.

## Corrections to the overview

- The unit sits below `tcl-diagnostics` and `tcl-optimiser`, not above them
  (see step 13).
- `semantic_optimisation` is not part of `tcl-optimiser`.
- "`irules_checks` belongs to the iRules library side" means `tcl-irules`, the
  domain crate, not `tcl-lib-irules`. The dialects-and-libraries page should
  say so. `analyser/irules_event_checks.rs` moves too.

## Review fixes (26 November 2026, deep review)

- **O14:** `UnitRule::check` writes `tcl_model::Diagnostic`, as `SiteRule` does; `CheckWarning` leaves the rule traits.
- **O2:** `tcl-semantic` sits at rank 10 below this crate (now 11); `AnalysisResult` projects into `DocumentFacts` (D-C), moved as it is here.
- **O9:** BPF rules come from `bpf-tcl-rules`, as iRules' do from `tcl-irules`.

## As built

### 257 (5 December 2026)

Handover: [`handover/257`](../../../work/name-handling/handover/257/README.md).

- **The crate.** `rust/tcl-diagnostics` (264 files, about 111k lines) holds
  `analyser` (with `AnalysisResult`, its report capture and its `BodyReport`
  implementation), `compiler_checks`, `auto_path_eval`, `dead_stores`,
  `issued`, `regex_source`, `script_arg`, `source_command_observation` and
  `table_value_provenance`. `irules_event_checks` moved with the analyser
  until item 285; `irules_checks` stays in `tcl-compiler` for it.
- **Moved down first.** The stub grammar and the declared-surface scan are
  `tcl_binding::stubs`; `source_graph` and `object_types` read the report
  through `BodyReport`, so `source_graph` stays whole in `tcl-compiler`; the
  analyser's unit queries are `FunctionUnit` methods; the report-body
  correspondence is `tcl_compiler::report_correspondence`;
  `HostEventContext` is `tcl_model::host_event`.
- **Above the compiler.** The analyser builds and reads compilation units, so
  the crate depends on `tcl-compiler` as a stand-in for `tcl-unit`, at layer
  4a rank 9, and swaps that edge when item 258 builds it. It has no edge to
  `tcl-optimiser` (item 284 moved the shared source scans to
  `tcl_compiler::source_reads` and `tcl_analysis::literal_numbers`), to
  `tcl-catalogue`, or to a `test-support` feature.
- **Rules.** `UnitRule`, `SiteRule`, `SiteContext`, `RuleSet` and
  `RuleSetId`; rules report `tcl_model::diagnostic::Diagnostic` and take a
  `FactView` and the walk's `ResolvedAnalysisInput`. An entry point registers
  a set with `Analyser::with_rules`. Item 257 introduced the interface.
  Item 285 adds the iRules rule set and registers it at the host entry points.
- **Visibility.** 60 items in `tcl-compiler` (and 5 re-exports) became
  public for the analyser and the compiler checks; none for a test. No
  `#[doc(hidden)]` item.
- **Consumers** (41 crates) name `tcl_diagnostics::<module>`;
  `retired-api-gate` rejects the old `tcl_compiler::` paths.
- **Measured** (item 90): after a one-line analyser edit, `cargo test -p
  tcl-codegen --no-run` recompiles nothing (item 256: three crates).
  Details in the handover.

### 284 (5 December 2026)

Handover: [`handover/284`](../../../work/name-handling/handover/284/README.md).

- **The crate.** `rust/tcl-optimiser` (52 files, about 24.1k lines) is
  `tcl-compiler/src/optimiser` with `increment_rewrite` and `read_schedule`,
  its only user. `elimination.rs` (2,080 lines, item 643) split its
  dead-store half into `elimination/dead_stores.rs`.
- **The lower calls.** `method_barrier` is `tcl_compiler::method_barrier`.
  The elimination scans are `tcl_compiler::source_reads`: they all read a
  `FunctionUnit` or the unit's module, so they stay with the unit rather
  than splitting toward `tcl-analysis`. `eq_ne_compares_as_strings` and the
  literal-number classifiers the optimiser shares with it are
  `tcl_analysis::literal_numbers`. The capsule report is
  `tcl_optimiser::original_body_optimiser_report(&capsule, registry,
  dialect)`; `MAX_OPTIMISER_WALK_DEPTH` and `semantic_optimisation` had
  already moved.
- **No analyser edge.** Item 257 placed the two source facts
  (`FunctionUnit::writes_externally_read_special_variable`,
  `tcl_binding::stubs::document_declared_surface`), so the optimiser names
  nothing in `tcl-diagnostics`.
- **Above the compiler.** The crate depends on `tcl-compiler` as a stand-in
  for `tcl-unit` (layer 4a, rank 9), as `tcl-native-plan` does; 38 compiler
  items became public for it. 21 crates name `tcl_optimiser::` directly.

