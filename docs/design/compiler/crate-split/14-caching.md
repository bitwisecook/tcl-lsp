# Step 14: caching after the split

Part of [splitting tcl-compiler](../crate-split-design.md). Item 495 carries
item 90's step 14, the last step of the split. It
follows the rule in [caching](../../../work/name-handling/caching-design.md#one-architected-layer):
lower crates are pure, and one database sits at the top. Builds on
[step 13](13-unit-and-db.md) (`tcl-unit`, `tcl-db`). The per-body tiers
(items 101 and 103, and 46–49 and 73) come later, after items 83 and 84.

## Current disposition inventory

The [memo ledger](../../../work/name-handling/ownership/memos.tsv) assigns
`constant`, `state`, `input` or `delete` to each current declaration. The
unused process-wide expression parser cache and the builtin binding rows
keyed only by spelling have been deleted. Builtin rows now come from the
selected binding baseline. The expression parser keeps coverage of profile
grammar and native function syntax through its regular parse entry point.
The iRule generator test checks the public output inventory and script setup
for event-reachable code. Its test-only capture counter and dev-feature edge
were removed.
`tcl-unit` no longer keeps the two test-only variable-escape trait sets or
the write-only taint solve counter. The compiler integration suite exercises
variable escape through the escape summary and the public registry view.

The SpecTcl loader retains a verified geometry receipt while it binds the
words from each braced body. It checks whole-body bytes once for each shared
image and revalidates independently allocated images.
The deferred-write scans own their procedure summaries, binding analysis and
original declaration sets. Their mutable traversal computes each result on
its first existing demand and uses it for the rest of that scan.
The original math-function walk retains one stamp result per site. The
W211 and W220 scans each own their lazily requested declaration report,
including an absent report. Original command-table timing reads the source
phase flag from the start-up environment snapshot.
The analyser owns the finite `foreach` reporting stack from its first entry.
The native source walk carries original variable operands with its boxed
argv and passes the receipt to completion routing. W113 reads the override
trait by exact name from the installed default registry.

The installed Jim surface supplies its immutable `info` member table and
derives the names at compile time. Jim namespace subcommand caches carry
the identity of their authored table. The full analyser walk owns its
optional workspace trace.
The conditional declaration check borrows the current frame and namespace
to compare ownership. The check keeps the existing rules for selected
frames and nested namespace identities.
The completed logical body walk attaches immutable parameter source prefixes
to the procedure card before the tape publishes it. Deferred-write tracing
reads its flag from the start-up environment snapshot. The registry admits
stock Jim 0.84 commands through its immutable roster of 149 observed names.
The source walk records Jim stock continuation candidates in point order.
Selected source and namespace views rebuild the index when they renumber
points. Advice validates the exact origin, baseline and publication owner
at the query. Rename tracing reads its runtime flag from the start-up
snapshot and keeps the separate compile-time trace switch.
The deferred-entry walk owns its namespace indexes through the fixpoint
and the called-body and layout phases. It builds an index on first eligible
use and retains the exact command-table owner for that walk. The lookup
trace reports the reached-call interval from the baseline geometry timer.
An import-slot request owns its document order and builds it on first use.
The semantic-token walk owns its entered script ranges and builds the
formal-parameter index when the analysed path first needs it.
W210 keeps the existing reachability computation and has no step counter.
Chain folding owns the writes of each script it folds, and the procedure
summary owns an index of the statements it looks up by source position. Each
is built on first use and dropped with its owner.

`cargo xtask memo-type` verifies the disposition and occurrence count for
each inventoried site. Its `--enforce` mode rejects rows that still need
deletion or transport. The remaining registry generation state and
analysis caches continue to require those changes. The retained-module
exception remains inside `tcl-db` until item 274, as described below.
The paired release checkpoint at `1ab4d6eae3` improved cold and repeat
measurements against Now 1. The small workspace point query after a
one-line edit rose from 134.67 ms to 152.78 ms at p95, above the proposed
5% threshold. A phase rerun measured a 6.53% increase at p95 and a
2.66% increase at the median. Publication readiness and definition
response both took longer in the tail. The comparison spans the split,
so each cache's contribution still needs measurement. [Paired results](../../../work/name-handling/handover/495-118b-119/README.md#item-495)

At `9183017a2f`, the 687-line repeat median increased from 683.65 ms to
1,121.84 ms on the paired release runner. Both versions emitted the same
diagnostic signatures. The baseline sped up after the first repeat, while
the candidate stayed in its first-repeat timing range. The candidate's
small-workspace after-edit p95 improved by 2.78%. The repeat regression
exceeds the proposed threshold. The paired workload leaves attribution to
individual caches open. [Measurements and repeat-only comparisons](../../../work/name-handling/handover/495-118b-119/README.md#item-495)

The paired comparison at `35e88ad735` reproduced the change against its
parent. Repeat median increased from 531.06 ms to 886.30 ms with matching
diagnostic signatures. A local release comparison restored only the two
substitution-clobber files from the parent and recovered the lower warm
timings in both run orders. Sharing the maps across solver rounds still
exceeded the latency threshold. Reading the substitution script before
module finalization also missed it in two opposite run orders. The
whole-file probe creates a fresh analyser each time. Sharing work inside a single solver invocation has a
shorter lifetime than reuse across analyser calls.
[Frame-clobber interval](https://github.com/bitwisecook/tcl-lsp/actions/runs/47886198934) · [Local comparison](../../../work/name-handling/handover/495-118b-119/README.md#item-495)

The earlier bounded substitution-clobber cache is temporarily restored on
`work`. Its two ledger entries are pending deletion. The other ownership
changes in `35e88ad735` stay in place. The repeat gate needs a measured
replacement that preserves the warm path and the Tcl behavior. The paired
confirmation of `9ecc737a43` against Now 1 matched all 21 diagnostic
signatures and cleared the repeat workload's 5% regression bound. The
repeat median moved from 570.04 ms to 536.16 ms (−5.94%).
[Repeat comparison](https://github.com/bitwisecook/tcl-lsp/actions/runs/47909377991/artifacts/16100978906)

## Problem

The design inventory grouped 245 rows before the test-only removals. The
[current memo ledger](../../../work/name-handling/ownership/memos.tsv)
contains 217 rows covering 263 sites. The largest owners are shown below.

| Crate | Rows | Sites |
|---|---:|---:|
| `tcl-registry` | 71 | 88 |
| `tcl-binding` | 59 | 68 |
| `tcl-lsp-server` | 20 | 33 |
| `tcl-lsp-session` | 15 | 19 |
| Other crates | 52 | 55 |

`tcl-db` is not in the ledger, as the database, but it holds
`RetainedModules`: a `Mutex<RetainedModuleTable>` inside a salsa input,
which is a hand-written 512-entry LRU (`memoised_units.rs:190–240`).

The caching design measured the cost of today's layering (`65261ff6`):

- a two-line script takes 63 ms cold and 17 ms per repeat;
- a 687-line file takes 2.16 s cold and 1.27 s per repeat;
- after 10 distinct documents the caps hold about 230 MB, and stay there.

Its faults 1–3 (memos salsa cannot see, versioned registries in globals, five
staleness mechanisms) are what this step removes for the compiler stack.

## Design

### The rule, per crate

| Crate | May hold |
|---|---|
| `tcl-source` … `tcl-native-plan`, `tcl-diagnostics`, `tcl-optimiser` | constants built from code, and nothing else: no `Mutex`/`OnceLock`/`thread_local!` memo, no `Box::leak`. Scratch lives in the call that needs it |
| `tcl-names` | its own identity interner, if item 274 keeps one: plain Rust, no salsa, usable by the VM, with no process-wide state; its scope comes from the owner of the analysis (a `tcl-db` input), never from a global counter |
| `tcl-db` | every cache: salsa queries with `lru` and byte budgets, and versioned inputs |

**No salsa interning for identity types.** `tcl-db` has 14
`#[salsa::interned]` structs (`ProcBodyKey`, `ItemBodyKey`, `FnLatticeKey`,
`OriginalCommandSlot`, …). They stay only as query keys. Their fields are
`tcl-names` identities (`OriginalCommandSlot` wraps `ByteCommandSlot` and a
`NamePolicyProtocol`), and no type with a `'db` lifetime leaves `tcl-db`. The
identities themselves are never salsa values, so `tcl-names` and the registry
stay salsa-free.

**Measured gate for keeping a cache.** A deleted memo comes back, as a
`tcl-db` query and never as a memo, only if deleting it raises one of these
by more than 5% on the analysis-performance corpus, under the `release`
benchmark profile in CI's benchmark job. Each deletion batch is measured
against the Now-1 baseline, not against the previous batch, so the 5% is a
cap on the total regression and small steps cannot add up past it:

- cold latency;
- latency after a one-line edit;
- the 687-line probe's repeat time.

The 5% threshold is a proposal for the owner to confirm. The measurement is
recorded beside the decision in this doc's table. It runs alongside the
deletions and never blocks one; a crossing turns the memo into a query.

**The same gate covers the integration design's queries.** Its § 5 adds
about twelve memoised query kinds (`generation`, `grammar_profile`,
`visible_names`, the two fact slices, `fact_tables`, `hook_table`,
`entry_selection`, `positioned_context`, `call_graph` and its per-component
projections, `component_summaries`, `body_summary`). Each is memoised only
if deleting it crosses this gate. The per-body fact slices start as
"recompute, no memo", because a pack edit recomputes every body's slice
and memoising them keeps one copy of registry rows per body resident.

How one memo row is decided:

```mermaid
flowchart TB
  row["a memos.tsv row"] --> isConst{"a constant built from code?"}
  isConst -- "yes" --> keep["constant: kept"]
  isConst -- "no" --> isState{"server state, not a memo?"}
  isState -- "yes" --> state["state"]
  isState -- "no" --> isInput{"a versioned registry or environment?"}
  isInput -- "yes" --> input["input to tcl-db"]
  isInput -- "no" --> delete["delete it, then measure"]
  delete --> gate{"over 5 percent on the latency gate?"}
  gate -- "no" --> deleted["delete"]
  gate -- "yes" --> query["query: a tcl-db query"]
```

### Original compiler inventory

The 102 original compiler rows were assigned one of four dispositions. The
ledger records where each remaining declaration lives after the split.

| Group | Rows (occ.) | Rows | Disposition |
|---|---|---|---|
| Constants built from code | 18 (20) | `OPS`, `TABLE`, `SET` (`definition_warnings`, `var_escape/helpers` ×2, `irules_checks`), `EMPTY` (`compilation_unit`, `object_types`), `EMPTY_OBJECT_TYPES`, `EMPTY_REALM`, `NO_ENV`, `MISSING` (`slot_presence`), `ROOT` (`advice_graph`), `SHARED` (`catalogue_seed`), `REGISTRY` (`irules_event_checks`, ×2), `LIMIT`, `MAX_PROJECTED`, `BODY_BARRIER_CAPACITY`, `REGION_PLAN_CAPACITY` | **Kept** as `const` or `LazyLock` constants. The ledger gets a `constant` waiver class, and the gate checks that the initialiser takes no runtime input. Exceptions: `REGISTRY` in `irules_event_checks` builds a profile registry, which becomes an input from `tcl-db` (item 262), and the four `thread_local!` capacity knobs become `const` |
| Instrumentation and switches | 14 (14) | `WorkspaceWalkTotals`, `SourceFunctionPhaseTotals`, `OriginalSourceQueryTotals`, `TRACED`, `Active` (`analysis_control`), `ENABLED` (`source_analysis_cache`), the `<module>` observers (`command_observers`, `original_command_table`, `host_structure_observer`), `capture`, `recent_capture`, `target` (`materialized_footprint`), `NAMES` (`root_owner_work`), `ORIGINAL_CORPUS_INPUTS` (a test corpus) | **Deleted.** A count that a tool needs becomes a return value of the call it measures, behind a `trace` feature that is off in every shipped build. The corpus TLS moves into `tcl-compiler-it` |
| Process-global memos and thread-locals | 21 (21) | `MEMOS` (`source_analysis_driver`, `source_origin`, `source_point_entry`), `INTERNER` (`source_origin`, `source_point_entry`), `ROWS` (`slot_presence`, ×2), `MEMO` (`frame_clobbers`, ×2), `CELL` (`environment_ingress`, `Box` + `OnceLock`), `root_bindings`, `SourceLookupSnapshot`, `SourcePointQuery`, `Memo` (`incomplete_body_metadata`), `build` (`phi_undef`), `arg_var_names`, `local_instance_classes_with_source`, `RECENT_WORDS`, `same_buffer`, `STRUCTURED_IR_SEGMENT_STACK` | **Deleted**, with three replacements. The two interners become `tcl-names` identities (`SourceOriginId`). `CELL` becomes the environment input. The reentrancy and scratch state (`STRUCTURED_IR_SEGMENT_STACK`, `same_buffer`, `RECENT_WORDS`) becomes an explicit parameter. `ROWS` is keyed by builtin name only, not by registry, which is a wrong-answer risk across registries, so it goes first |
| Memos inside values | 49 (60) | `BindingBaseline`, `OriginalSourceAnalysisMemo` ×3, `PointBindingMemo`, `SourceBindingPoint`, `SourceHeadProjectionCache`, `SourceLookupSnapshot`, `MEMO` (`conditional_source`, `region` ×3, `lowering/configuration`), `OriginalSingleSourceCutSurvey`, `DeclarationFlowInventory` ×2, `SourceDeclarationFlowCache` ×2, `OriginalDeclarationSourceOperandCache` ×2, `OriginalProcedureStaticReadAlternatives`, `DeferredBodyIndexCache`, `DeferredNamespaceIndexCache`, `TableIndexEntry`, `JimStockContinuationMemo`, `LayoutProjectionMemo`, `SourceBindingTimeline`, `DerivedRows` ×2, `SourceNamespaceSet` ×2, `SourceCompilerNameEffectsCache`, `original_word_function_occurrences`, `OriginalRealmQueryMemo`, `ProjectionEntry` ×2, `BodyProjectionMemo`, `InvocationProjectionMemo`, `RetainedSourceBodyInventory`, `ModuleProjectionMemo`, `DerivedIndexes`, `InventoryIndexCache`, `NamespaceLedger` ×2, `SourcePointGraphMemo`, `ParameterSourcePrefixCache`, `PreparedSourceNativeInvocation`, `OriginalInvocationBindingCache`, `OriginalCommandTokenCache`, `OriginalSourceCutBodyLayout`, `SemanticValueProjection`, `HierarchyCache`, `SourceWordsMemo`, `FiniteForeachReportingState`, the `dead_stores` advice cells ×2, `Scan`/`SourceScan` (`deferred_writes`) | **Deleted.** Where a value's own index is read many times per analysis (the deferred-body and namespace indexes, `DerivedIndexes`, `NamespaceLedger`, `SourceBindingTimeline`), it becomes an ordinary field computed when the value is built: no interior mutability, and equality is no longer transparent to it. Everything else is recomputed per call |

### What becomes a database query

Three caches cross a unit boundary that the
[architecture plan](../../../work/name-handling/architecture-tidy-plan.md)
names (source file, binding per file, body unit, summaries per unit). They
become `tcl-db` queries if the gate above shows their cost:

| Today | Boundary | Query |
|---|---|---|
| `source_analysis_cache` (`root_bindings`, 16 whole `SourceCommandBindings` per thread) and `source_analysis_driver` `MEMOS` (`OriginalSourceAnalysisMemo` per owner) | binding per file | `source_bindings(db, file, entry: SourceEntryKey) -> Arc<SourceCommandBindings>`, keyed on the step 7 `SourceAnalysisCacheKey` (content image, config, frame, registry key, entry) and, for child sources, the parent's `BodyReportKey` |
| `SourceWordsMemo` (`analyser/types/result_caches.rs`), which binding reads through `memoise_source_words` | source file | `source_words(db, file) -> Arc<SourceWords>` |
| `RetainedModules` (512-entry LRU in an input) | body unit | `lowered_document_module` already has `lru = 512` (`memoised_units.rs:132`). The table exists because a re-lowering after eviction mints new procedure identities, so every lattice key built from them is new (#2543, `memoised_units.rs:180–188`). The cause is `ProcedureIdIssuer`'s process-wide `NEXT_SCOPE` counter (`tcl-core-types/src/body_identity.rs:24`). It is deleted once item 274 derives procedure identities from a `tcl-db` input (file id, definition site, incarnation) and deletes `NEXT_SCOPE` ([step 3](03-tcl-names.md#identity-with-274)), and kept until then as the one documented exception |

The existing whole-file and per-body queries in `tcl-db` (analysis,
compilation unit, compiler checks, tokens, symbols, folding, item bodies,
lattices, lowering, taint and optimisation summaries) are unchanged in this
step. Step 13 moves the feature queries out of `tcl-db`; after 289 they are
plain functions, and a memo for one, if this gate asks for it, is a
`tcl-lsp-session` query.

### Original inventory for the other crates

The design assigned the other original rows to the items listed below. The
ledger follows the current crate paths.

| Rows | Disposition | Item |
|---|---|---|
| `tcl-registry`, 50 versioned registry, profile, context, assembly, pack-hook and snapshot statics (`REGISTRIES`, `CONTEXTS`, `PROFILES`, `PROJECTED_PROFILES`, `LEAKED*`, `CORE_SURFACE_REGISTRIES`, assembly `CACHE`/`LOWERED`, `BY_IDENTITY`, `PLANS`, `LIVE`, …) | become `tcl-db` inputs with `Arc` handles; the registry core takes surfaces as input | caching plan step 2, item 262 |
| `tcl-registry`, 9 leaks and interners (`security_floor` ×3, `dialects` `INTERNED`/`MAP`, `pack_hooks/thunks` ×3, `construction::insert`) | deleted: `Arc<str>` or `tcl-names` identities in place of `Box::leak` | caching plan step 1, item 262 |
| `tcl-registry`, 5 `value_transfer/reference_body` and `literal` memos | deleted with item 117's evaluation move (step 10) | 117 |
| `tcl-registry`, 4 thread-local scratch (`extension_host`, `invocation_words`, `pack_hooks::is_cacheable`, `spec` credential names) | deleted: explicit parameters | 262 |
| `tcl-registry`, 17 constants (`KEYWORDS`, `OPTIONS`, generated `SPECS`, `NAMES`, `WORDS`, `HASH`, …) | kept, under the `constant` waiver | — |
| `tcl-lsp-server` 36, `tcl-lsp-core` 12, `tcl-cli-support` 4, `tcl-mcp` 2 | mostly server state, not memos (`DocumentStore`, `BackendState`, publication, scheduling). The caches among them (`SemanticTokensCache`, `PerUriCaches`, `workspace_index` `Derived`, the package-resolver survey cache, `script_walk` `WalkFacts`) fold into `tcl-db` queries | caching plan step 4 (one pipeline), after items 83 and 84 |
| `tcl-expr` parser `CACHE`, `tcl-codegen` `validate_native_function`, `tcl-irules` `TABLES`, `IrulesExecutableCommand` | parser cache deleted (expression parses are per word); `TABLES` is a constant; the other two are deleted | this step |

The ledger gains a `disposition` column, with one of `constant`, `delete`,
`query:<name>`, `input` or `state`. Every row gets one.

Four of today's rows, before and after (`slot_presence.rs` is
`command_binding/original_command_table/slot_presence.rs`):

**Before:**

```text
# Source path	Fact or grammar	Declaration and operation	Waiver reason	Occurrences
rust/tcl-compiler/src/.../slot_presence.rs	analysis-memo	MISSING:LazyLock	-	1
rust/tcl-compiler/src/.../slot_presence.rs	analysis-memo	ROWS:Mutex	-	1
rust/tcl-compiler/src/.../slot_presence.rs	analysis-memo	ROWS:OnceLock	-	1
rust/tcl-lowering/src/lowering/configuration.rs	analysis-memo	MEMO:OnceLock	-	1
```

**After:**

```text
# Source path	Fact or grammar	Declaration and operation	Waiver reason	Occurrences	Disposition
rust/tcl-binding/src/.../slot_presence.rs	analysis-memo	MISSING:LazyLock	constant	1	constant
rust/tcl-binding/src/.../slot_presence.rs	analysis-memo	ROWS:Mutex	-	1	delete
rust/tcl-binding/src/.../slot_presence.rs	analysis-memo	ROWS:OnceLock	-	1	delete
rust/tcl-lowering/src/lowering/configuration.rs	analysis-memo	MEMO:OnceLock	-	1	delete
```

The `delete` rows leave the ledger when their memos are gone, which is
the verification below.

## Work list

1. Add the `disposition` column to `memos.tsv`, filled from the tables above,
   and the `constant` waiver class to the gate.
2. Delete the instrumentation group, then the process-global group:
   - `slot_presence` `ROWS` first;
   - then the interners into `tcl-names`;
   - then `environment_ingress` `CELL` into an input.
3. Delete the memos inside values, one crate at a time from the bottom
   (`tcl-binding` holds 40 of the 49). Record the gate measurement per
   deletion batch.
4. Add `source_bindings` and `source_words` to `tcl-db` only if step 3's
   measurements cross the gate.
5. Delete `RetainedModules` once item 274's content-derived procedure
   identities land; check with #2543's pack-churn loop that memory stays flat.
6. Turn the memo gate to "no `Mutex`/`OnceLock`/`thread_local!` memo or
   `Box::leak` outside `tcl-db` and `tcl-names`", with constants exempt.

## Verification

- `memos.tsv` has no `delete` row left. No `tcl-compiler`-derived crate has
  a row other than `constant`.
- The memo gate passes in enforcing mode.
- **Determinism.** Fresh-versus-warm differential runs agree on the
  analysis-performance corpus, and randomised in-process test order gives
  the same failset.
- **Measured**, before and after, on release builds:
  - the caching probe (two-line and 687-line, cold and repeat);
  - resident memory after 10 and 40 distinct documents (230 MB today);
  - the per-keystroke latency budget;
  - the W210 per-procedure spike (37–50 ms, budget 50 ms).

## Risks

- **Latency regressions from deleted memos.** Some memos exist because a
  walk revisits the same body many times. The gate turns those into queries
  rather than restoring them, but each needs a key that captures everything
  the memo keyed on implicitly through pointer identity.
- **Pack-churn memory** (#2543) is mostly in the registry rows. It falls only
  when item 262 lands, not with this step alone.

## Corrections to the overview

- "Identity types do not use salsa interning": `tcl-db` keeps 14 interned
  query keys, which is consistent with the rule only if their fields are
  `tcl-names` identities and no `'db` type leaves `tcl-db`. The overview
  should say that.
- The memo inventory counts are 245 ledger rows, not "about 110 caches". The
  difference is constants, instrumentation and server state, which this doc
  classifies separately.

## Review fixes (26 November 2026, deep review)

- **F13:** each deletion batch is measured against the Now-1 baseline, so 5% caps the total; one `release` benchmark profile in CI.
- **F5:** the gate covers the integration design's § 5 queries; per-body fact slices start as "recompute, no memo".
- **M3:** `RetainedModules`' cause is `NEXT_SCOPE`; 274 derives the issuer from a `tcl-db` input.
- **C1 (D-C):** the feature queries leave `tcl-db` as plain functions, any memo in `tcl-lsp-session`.
- **Plan pass (D-D revised).** The step-3 link points at the renamed *Identity with 274* section.
