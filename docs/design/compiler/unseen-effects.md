# Unseen effects: what code the module cannot see may do

Code the analyser cannot read runs in most real programs: a command the
module does not define (resolved by `unknown`, an autoloader, a package the
host loads), a computed head (`$cmd …`, `{*}$prefix`), a rebound name whose
new target nothing can name, a file a body `source`s, or a host callback.
That code can reach the frame that called it — directly, for a sourced file,
or through `uplevel` / `upvar` for a command — and there it may write, read,
`unset` or trace any variable, or rebind any command.

Each pass that needs an answer used to decide one for itself. This page
lists every such site (the inventory), then the one fact that replaces the
ad-hoc copies and the two policies its consumers choose between.

## The fact and the policies

`FunctionUnit::unseen` (`crate::unseen_effects::UnseenEffects`) is computed
once per function, beside `dynamic_names`, from the CFG builder's
`SyntheticMarker::UnseenCall` markers and the function's computed-name
barrier. It holds:

- each **site** — a `(block, statement)` where unseen code may run — with its
  kind:
  - `SourcedFile`: a file the function sources. Its code runs in the
    function's own frame.
  - `Command`: anything else the CFG builder marks — a computed head, a
    literal head the module cannot name, a head a `rename` or an alias may
    have moved, an embedded `[…]` command of any of those kinds. Its code
    runs in a frame of its own and reaches this one through `uplevel` /
    `upvar` (or, at the top level, by global name).
- the function's own **by-name** accesses (`set $n v`, `[set $n]`,
  `unset $n`, and a callee's opaque caller-frame effect), as
  `DynamicNameBarrier`. These are written in the function's text, so both
  policies read them the same way.

Every site may do anything: install a variable trace, rebind or delete a
command, and read, write or unset any variable of every frame it reaches
(`UnseenSite::powers`). What differs is which frames a consumer assumes it
reaches:

| Site | Frame it runs in | Reaches the current frame | Global / namespace |
|---|---|---|---|
| `SourcedFile` | the current frame | directly | by name |
| `Command`, at the top level | its own | directly: the current frame is the global one | by name |
| `Command`, in a procedure | its own | only through `uplevel 1` / `upvar 1` | by name |

`Policy` names the assumption, and every consumer passes one explicitly:

- **`Policy::Sound`** — every site reaches the current frame. For anything
  that rewrites code: the O1xx folds and eliminations, the minifier. A
  rewrite never uses `Lenient`.
- **`Policy::Lenient`** — only a site that reaches the current frame
  *directly* counts. A callee would need `uplevel 1` or `upvar 1` on a name
  it is not handed, which the per-name abstention
  (`interprocedural::collect_opaque_callee_name_args`) already answers. For
  diagnostics, where a false positive costs more than a missed warning.

The queries, on the view `UnseenEffects::view(policy)`:

| Query | Quantifier | Meaning |
|---|---|---|
| `sites()` | — | the counted sites |
| `runs_at(block, index)` | — | may unseen code run at this statement |
| `ran_before_may(block, index)` | reachability (≥ 1 edge) | on **some** path, a counted site ran before this point: a trace it added may fire here |
| `ran_before_must(ssa, block, index)` | dominance | on **every** path a counted site ran before this point: a name it may have set reads as possibly set |
| `may_read_by_name()` / `may_write_by_name()` / `may_destroy_by_name()` | function-wide | the function's own computed-name accesses |

`ran_before_may` and `ran_before_must` answer different questions and must
not be swapped: a rewrite that keeps a store a trace may observe needs the
"may" form, and a diagnostic that stays silent on a read the code may have
satisfied uses the "must" form.

### Why `Sound` counts every command in a procedure

Inside a procedure, a command the module cannot see can install a write trace
in its caller's frame. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0,

```tcl
proc tr {n1 n2 op} {upvar 1 $n1 v; puts "trace $v"}
proc foo {} {uplevel 1 {trace add variable f write tr}}
proc p {} {foo; set f 0; set f 1}
p
```

prints `trace 0` and `trace 1`. With `foo` defined in another file, `tcl opt`
removed both stores (O109 and O126) because the dead-store pass counted only a
sourced file as a site inside a procedure (#2881's first version). Under
`Policy::Sound` the call to `foo` is a site, so both stores stay.

### Known residual: unseen code reached through a module procedure

A procedure of the module that itself calls unseen code is not a site in its
caller: `proc q {} {foo}; proc p {} {q; set f 0; set f 1}` with
`foo` running `uplevel 2 {trace add variable f write tr}` prints `trace 0`,
`trace 1` on every release above, and O109 / O126 still remove both stores.
Closing it needs a per-procedure "may run unseen code past its caller"
summary (`ProcSummary::has_unknown_calls` is transitive but is not available
when the unit is built). Tracked as a follow-up; `Sound` covers only the
sites the CFG builder marks.

## Head identity

Whether a command head is a source of unseen code is the head resolver's
verdict (`ModuleCommandBindings::resolve_head(..).is_unseen()`: a computed
head, an unknown command, or a rebinding nobody can name), applied by the CFG
builder under the bindings in force at the call and recorded as a marker.
`UnseenEffects` reads the markers and never re-derives a head's identity. Its
only head question, which `UnseenKind` labels a site, asks the resolver's
spelling (`crate::realm::HeadSpelling::of_statement(..).is_computed()`).

## Inventory

Every site that reasons about unseen code, what it assumes, and whether it
feeds a rewrite or a diagnostic. "Migrated" names the policy it now passes.

### Producers (the inputs; not policy decisions)

| Site | What it answers | Used by |
|---|---|---|
| `cfg_builder::CfgBuilder::{call_is_unseen, head_is_unseen, command_reaches_unseen, embedded_reaches_unseen}` → `Statement::unseen_call_marker` | where unseen code runs, under the bindings in force there; marks a procedure body as the top level | every consumer below, through the markers |
| `cfg_builder::CfgBuilder::record_caller_frame_barrier` → `cfg::Function::caller_frame_barrier[_except_computed_heads]` | a known callee's opaque caller-frame effect | `dynamic_names`, `unwritten_instance_vars` |
| `dynamic_names::dynamic_name_barrier` → `FunctionUnit::dynamic_names` | computed-name reads / writes / destroys in the function | `UnseenEffects` (by-name), SCCP trace input, `dynamic_barrier_blocks_value_motion` |
| `ssa::SsaFunction::{unseen_call_versions, value_clobbers}`, `slot_allocation::unseen_call_live_names` | every marker reads and may overwrite every name live across it | SCCP `clobber_at_unseen_call`, type inference, taint, provenance, W211, W220, O109 / O126 |

The SSA's per-marker model is already sound in both directions (every marker
reaches every live local), so it stays where it is: it is the per-name,
per-version half of the same fact, and `UnseenEffects` is the per-point half.

### Policy sites consolidated by S12

| Site | PR | Question | Assumed | Feeds | After S12 |
|---|---|---|---|---|---|
| `ir_helpers::frame_unseen_call_sites` | #2881 | which markers reach the frame | top level: all; procedure: sourced file only | W210 **and** O109 / O126 | deleted; `UnseenEffects::view(policy).sites()` |
| `optimiser::elimination::StoreObservers::{of, unseen_code_ran_before}` | #2881 | may a trace added by unseen code observe this store (may, reachability) | the W210 site set — **unsound** in a procedure | O109, O126 (`emit_dead_stores_and_unused`), the manager's const-dead-store coupling | `Policy::Sound`, `ran_before_may` |
| `analyser::diagnostics::helpers::{collect_unseen_call_sites, unseen_call_before}`, `UndefSuppression::unseen_call_sites`, `PhiUndefCtx::unseen_calls` | #2871 | did unseen code run before this read on every path (must, dominance) | the W210 site set, restricted to the considered blocks | W210 statement reads, phi incoming, `return` reads | `Policy::Lenient`, `ran_before_must` |
| `dataflow::return_read_fires_w210` (`fu.dynamic_names.writes`) | #2885 | may a computed-name write have set this `return` read | function-wide | W210 | `Policy::Lenient`, `may_write_by_name` |
| `dataflow::emit_read_before_set_diagnostics` (`fu.dynamic_names.writes`) | — | as above, statement reads | function-wide | W210 | `Policy::Lenient`, `may_write_by_name` |
| `dataflow::emit_dead_store_diagnostics` (`fu.dynamic_names.reads`) | — | may a computed-name read observe any store | function-wide | W220 | `Policy::Lenient`, `may_read_by_name` |
| `dataflow::emit_unused_variable_diagnostics` (`fu.dynamic_names.reads`) | — | as above | function-wide | W211 | `Policy::Lenient`, `may_read_by_name` |
| `optimiser::elimination::emit_dead_stores_and_unused` (`fu.dynamic_names.reads`) | — | as above | function-wide | O109, O126 | `Policy::Sound`, `may_read_by_name` |
| `dataflow::loop_writes` (`fu.dynamic_names.writes`, any marker in the loop) | — | may unseen code write a loop variable | every marker | W240 / W241 / W242 | `Policy::Sound` view of the loop's blocks (it already counted every marker), `may_write_by_name` |

### Related, left with their owners

| Site | PR | Why it stays | Feeds |
|---|---|---|---|
| `command_binding::statement_head_is_computed`, `literal_command_tail`, `apply_embedded_command_transition`, `mark_computed_head_call` | #2864 | head identity belongs to the resolver (`crate::realm::HeadVerdict`); `UnseenEffects` reads its verdict through the CFG markers and labels a site with `HeadSpelling` | the binding lattice, then every trust consumer |
| `cfg_builder::statement_has_literal_head`, `unwritten_instance_vars::statement_head_is_computed` | — | copies of the head test, folded into S16's resolver | CFG marking, W1xx instance-variable checks |
| `unit_scope::UnitCallerView::declines_seeding` | #2884 | unseen **callers** of the unit, a module-scope fact decided before any unit is built; it has one owner and one (sound) answer, and feeds the SCCP seed both rewrites and diagnostics read | parameter seeding |
| `native_integer_proof` `BindingSafeDirectCaller` | #2884 review | the same unseen-caller question in codegen; follow-up | codegen |
| `elimination::store_observed_outside_ssa`, `SsaFunction::has_root_frame_peer` in `store_is_seen_elsewhere` | #2852 | root-frame aliasing, not unseen code; S17 (`StoreObservers` as the one store-observer owner) | O109, O126, W211, W220 |
| `FunctionUnit::dynamic_barrier_blocks_value_motion` | — | already one function-wide owner over `dynamic_names`; reads the same by-name fact | O102, O104, O119, O125, O130, IRULE3103 |
| `same_frame_links` (`dynamic_names.destroys`), `irules_checks` (`dynamic_names.is_clear()`), `uri_split` (any marker), `unresolved` (marker spans), `interprocedural::collect_opaque_callee_name_args` (marker after a call) | — | whole-function abstentions or span lookups that already count every marker; no frame-reach policy to choose | W2xx link checks, IRULE checks, W123 |

## Related

- [frame-effect-summaries.md](frame-effect-summaries.md) — what a *known*
  callee does to its caller's frame.
- [cfg-ssa-fact-model.md](cfg-ssa-fact-model.md) — markers, clobbers and the
  existence rung.
- [precision-limitations.md](precision-limitations.md)
- KCS: [O109](../../kcs/codes/kcs-optimisation-o109-dead-store.md),
  [O126](../../kcs/codes/kcs-optimisation-o126-unused-variable-removal.md).
