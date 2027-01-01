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

`FunctionUnit::unseen_effects` (`crate::unseen_effects::UnseenEffects`) is
computed once per function, beside `dynamic_names`, from the CFG builder's
`SyntheticMarker::UnseenCall` markers and the function's computed-name
barrier. It holds:

- each **site** (`UnseenSite`): a `(block, statement)` where unseen code may
  run, with its kind:
  - `SourcedFile`: a file the function sources. Its code runs in the
    function's own frame.
  - `Head`: a call whose head is spelled at run time (`$cmd …`).
  - `Command`: anything else the CFG builder marks: a literal head the
    module cannot name, a head a `rename` or an alias may have moved, an
    embedded `[…]` command of any of those kinds.

  A `Head` or `Command` site's code runs in a frame of its own and reaches
  this one through `uplevel` / `upvar` (or, at the top level, by global
  name).
- the function's own **by-name** accesses (`set $n v`, `[set $n]`,
  `unset $n`, and a callee's opaque caller-frame effect), as
  `DynamicNameBarrier`. These are written in the function's text, so both
  policies read them the same way — with one exception: a callee's
  caller-frame script that spells every name it writes
  (`uplevel 1 [list set from 1]`, `uplevel 1 {incr n}`) could write another
  name only if code the module cannot see installs a command under one of
  its relative heads in the caller's namespace, or rebinds the `list` that
  builds it (`UpvarInfo::caller_frame_spelled_writes`). `Sound` counts such
  a call as a write by name; `Lenient` counts only the names it spells,
  which the call's `defs` already carry (C214). A computed script
  (`uplevel 1 $body`, `uplevel 1 [list set from $v]`), one that runs a
  command that is not the registry's, or one that writes a computed name,
  sources a file or evaluates a computed script, is a write by name under
  both.
- whether nothing was read at all: a complexity-guarded unit's fact is
  `UnseenEffects::unknown()`, under which every query answers that unseen
  code may run anywhere and do anything.

Every site may do anything: install a variable trace, rebind or delete a
command, and read, write or unset any variable of every frame it reaches.
What differs is which frames a consumer assumes it reaches:

| Site | Frame it runs in | Reaches the current frame | Global / namespace |
|---|---|---|---|
| `SourcedFile` | the current frame | directly | by name |
| `Head` / `Command`, at the top level | its own | directly: the current frame is the global one | by name |
| `Head` / `Command`, in a procedure | its own | only through `uplevel 1` / `upvar 1` | by name |

`Policy` names the assumption, and every consumer passes one explicitly:

- **`Policy::Sound`** — every site reaches the current frame. For anything
  that rewrites code: the O1xx folds and eliminations, the minifier. A
  rewrite never uses `Lenient`.
- **`Policy::Lenient`** — only a site that reaches the current frame
  *directly* counts. A callee would need `uplevel 1` or `upvar 1` on a name
  it is not handed, which the per-name abstention
  (`interprocedural::collect_opaque_callee_name_args`) already answers. For
  diagnostics, where a false positive costs more than a missed warning.

The queries, on the view `UnseenEffects::view(policy)` (the function's own
frame) or `view_in_frame(policy, global)` (a frame a caller knows better, as
W210's `BodyFrame` does), optionally narrowed with `within(blocks)`:

| Query | Quantifier | Meaning |
|---|---|---|
| `sites()` | — | the counted sites |
| `may_run()` | function-wide | may unseen code run anywhere in the function, whatever frame it reaches (the same under both policies) |
| `runs_in(blocks)` | — | may unseen code run in one of these blocks, whatever frame it reaches (the same under both policies) |
| `ran_before_may(block, index)` | reachability (≥ 1 edge) | on **some** path, a counted site ran before this point: a trace it added may fire here |
| `ran_before_must(ssa, block, index)` | dominance | on **every** path a counted site ran before this point: a name it may have set reads as possibly set |
| `may_read_by_name()` / `may_write_by_name()` | function-wide | the function's own computed-name accesses; under `Lenient`, `may_write_by_name` leaves out a callee's caller-frame script that spells its names |

A consumer that knows what the code of some site does narrows the view with
`clearing(cfg, harmless)`, which drops the sites `harmless` clears and
answers `ran_before_may` over the reach of the rest. The dead-store pass is
the one such consumer: #2881 clears a marker whose every command is a pure
procedure of the module surely defined before the caller may first run
(`elimination::QuietCallees`, over `ProcSummary::defined_callees`). The CFG
marks such a call because, in source order, its head is not yet bound where
the caller's text sits; the procedure's body adds no trace. That timeline
question belongs to the head resolver, and moves there when it reads
bindings by when the caller may run rather than by source order.

`ran_before_may` and `ran_before_must` answer different questions and must
not be swapped: a rewrite that keeps a store a trace may observe needs the
"may" form, and a diagnostic that stays silent on a read the code may have
satisfied uses the "must" form.

The explorer's semantic view lists each function's sites with the policies
that count them (`unseenEffects`).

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
| `cfg_builder::CfgBuilder::{call_is_unseen, head_is_unseen, command_reaches_unseen, replay_embedded_bindings}` → `Statement::unseen_call_marker` | where unseen code runs, under the bindings in force there; marks a procedure body as the top level. A call to a document-declared stub is such code unless the stub is plain and states `-frame own` or `-frame none`; an `-extension` stub always is ([stubs](../../kcs/kcs-howto-annotate-commands-with-stubs.md)) | every consumer below, through the markers |
| `cfg_builder::CfgBuilder::record_caller_frame_barrier` → `cfg::Function::caller_frame_barrier[_except_computed_heads]`, `caller_frame_unspelled_writes` | a known callee's opaque caller-frame effect; the part of its writes no spelled script accounts for | `dynamic_names`, `unwritten_instance_vars`; `UnseenEffects::build` |
| `dynamic_names::dynamic_name_barrier` → `FunctionUnit::dynamic_names` | computed-name reads / writes / destroys in the function, those of its nested scripts, loop and handler variable lists and same-frame aliases included | `UnseenEffects` (by-name), SCCP trace input, `dynamic_barrier_blocks_value_motion` |
| `ssa::SsaFunction::{unseen_call_versions, value_clobbers}`, `slot_allocation::unseen_call_live_names` | every marker reads every version that reaches it, through phis too, and may overwrite every name live across it; the caller-frame-opaque marker (`p $name` to an `upvar` helper) reads the same way | SCCP `clobber_at_unseen_call`, type inference, taint, provenance, W211, W220, O109 / O126 |

The SSA's per-marker model is already sound in both directions (every marker
reaches every live local), so it stays where it is: it is the per-name,
per-version half of the same fact, and `UnseenEffects` is the per-point half.

### Policy sites consolidated by S12

| Site | PR | Question | Assumed | Feeds | After S12 |
|---|---|---|---|---|---|
| `ir_helpers::frame_unseen_call_sites`, `ir_helpers::UnseenFramePolicy` | #2881 | which markers reach the frame | top level: all; procedure: sourced file only (`Lenient`) or every marker (`Sound`, #2881's rework) | W210 **and** O109 / O126 | deleted; `UnseenEffects::view(policy).sites()`, and `unseen_effects::Policy` supersedes `UnseenFramePolicy` |
| `optimiser::StoreObservers::{of, traced_unseen_before, unseen_observes_move}` (S17 moved it to `optimiser/store_observers.rs`) | #2881 | may a trace added by unseen code observe this store (may, reachability); may unseen code run between a store and where a rewrite moves it | the W210 site set — **unsound** in a procedure, until #2881's rework took `Sound` with its own reachability walk | O109, O126 (`emit_dead_stores_and_unused`), the manager's const-dead-store coupling, O104 / O130 chain folding and O125 code sinking (S17) | `Policy::Sound`, `clearing` the quiet callees, `ran_before_may` |
| `analyser::diagnostics::helpers::{collect_unseen_call_sites, unseen_call_before}`, `UndefSuppression::unseen_call_sites`, `PhiUndefCtx::unseen_calls` | #2871 | did unseen code run before this read on every path (must, dominance) | the W210 site set, restricted to the considered blocks | W210 statement reads, phi incoming, `return` reads | `Policy::Lenient`, `ran_before_must` |
| `dataflow::return_read_fires_w210` (`fu.dynamic_names.writes`) | #2885 | may a computed-name write have set this `return` read | function-wide | W210 | `Policy::Lenient`, `may_write_by_name` |
| `dataflow::emit_read_before_set_diagnostics` (`fu.dynamic_names.writes`) | — | as above, statement reads | function-wide | W210 | `Policy::Lenient`, `may_write_by_name` |
| `dataflow::emit_dead_store_diagnostics` (`fu.dynamic_names.reads`) | — | may a computed-name read observe any store | function-wide | W220 | `Policy::Lenient`, `may_read_by_name` |
| `dataflow::emit_unused_variable_diagnostics` (`fu.dynamic_names.reads`) | — | as above | function-wide | W211 | `Policy::Lenient`, `may_read_by_name` |
| `optimiser::elimination::emit_dead_stores_and_unused` (`fu.dynamic_names.reads`) | — | as above | function-wide | O109, O126 | `Policy::Sound`, `may_read_by_name` |
| `dataflow::loop_writes` (`fu.dynamic_names.writes`, any marker in the loop) | — | may unseen code write a loop variable or end the loop | every marker | W240 / W241 / W242 | `Policy::Lenient`, `runs_in` the loop's blocks (no policy question, below) and `may_write_by_name` |
| `tcl-lsp-core::minify::compact_names` (no unseen-code check) | — | may code the analyser cannot see reach a frame whose variables are renamed | nothing: renamed beside unseen code — **unsound** | `tcl minify --compact`, `--aggressive` | `Policy::Sound`, `may_run` over every unit, built with the document's stub declarations: any site bars variable renaming in every scope |

### Where unseen code runs is no policy question

The policies differ in which frames a site's code reaches, not in where it
runs, so `may_run` and `runs_in` count every site under both. Running alone
can decide a diagnostic: a command that names no variable of the frame can
still end a loop it runs in. On tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
9.1.0,

```tcl
proc foo {} {global n; if {[incr n] == 3} {return -code break}}
set n 0
proc p {} {set i 0; while {$i < 10} {foo}; return "ended i=$i"}
puts [p]
```

prints `ended i=0`, and a `foo` that raises ends the loop too. So
`loop_writes` (W240 to W242) reads `Policy::Lenient` and still keeps W241
and W242 away from a loop any unseen code runs in, as it always did: its
results do not change.

### Rewrites made more conservative

Each was unsound before S12, as tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and
9.1.0 show, and has a test:

- **O109 / O126** keep a store any `Sound` site may have traced (#2881,
  whose rework made the same change):
  `value_transfers_cli_opt::opt_keeps_a_store_an_unseen_commands_trace_observes`
  runs the rewrite under every pinned tclsh;
  `optimiser::a_store_after_a_sourced_file_may_fire_its_trace` has `foo`
  itself, and `optimiser::a_store_after_an_unseen_command_may_fire_its_trace`
  a computed head, a substitution, a branch and a loop.
- **`minify --compact`** renames no variable while any `Sound` site exists:
  with `foo` defined elsewhere as `uplevel 1 {set longname 2}`,
  `proc p {} {set longname 1; foo; return $longname}` returns 2, and returned
  1 once renamed; so do a computed `$c` head and a top-level `foo` that adds
  an execution trace (`minify::tests::compact_unseen_code_blocks_all_scopes`),
  a call to `upvar` after `rename upvar peek` (it reaches `unknown`) and to
  `peek` after `rename $old peek`
  (`minify::tests::rename_barriers_follow_the_resolved_head`), and a stubbed
  command that states no frame effect (`stub_arg_roles`). An `-extension`
  stub fences too, whatever its other flags, as the stub contract has it.

### Related, left with their owners

| Site | PR | Why it stays | Feeds |
|---|---|---|---|
| `command_binding::statement_head_is_computed`, `literal_command_tail`, `apply_embedded_command_transition`, `mark_computed_head_call` | #2864 | head identity belongs to the resolver (`crate::realm::HeadVerdict`); `UnseenEffects` reads its verdict through the CFG markers and labels a site with `HeadSpelling` | the binding lattice, then every trust consumer |
| `cfg_builder::statement_has_literal_head`, `unwritten_instance_vars::statement_head_is_computed` | — | copies of the head test, folded into S16's resolver | CFG marking, W1xx instance-variable checks |
| `unit_scope::UnitCallerView::declines_seeding` | #2884 | unseen **callers** of the unit, a module-scope fact decided before any unit is built; it has one owner and one (sound) answer, and feeds the SCCP seed both rewrites and diagnostics read | parameter seeding |
| `native_integer_proof` `BindingSafeDirectCaller` | #2884 review | the same unseen-caller question in codegen; follow-up | codegen |
| `optimiser::store_observers::{ObservedNames, root_frame_peers}` (S17: replaces `elimination::store_observed_outside_ssa`, `store_is_seen_elsewhere`, `SsaFunction::root_frame_peers`) | #2852, #2869 | root-frame aliasing and alias-observed links, not unseen code; one owner with `StoreObservers` | O104, O109, O125, O126, O130, W211, W220, and `VarObservability`'s readers |
| `FunctionUnit::dynamic_barrier_blocks_value_motion` | — | already one function-wide owner over `dynamic_names`; reads the same by-name fact | O102, O104, O119, O125, O130, IRULE3103 |
| `same_frame_links` (`dynamic_names.destroys`), `irules_checks` (`dynamic_names.is_clear()`), `uri_split` (any marker), `unresolved` (marker spans), `interprocedural::collect_opaque_callee_name_args` (marker after a call) | — | whole-function abstentions or span lookups that already count every marker; no frame-reach policy to choose | W2xx link checks, IRULE checks, W123 |

### A store in a branch ahead of an unseen call

`if {$c} {set q 1}; other $c` may read `q` in `other`, through a merge of the
store with the version before it. The two consumers ask different questions of
the SSA form (#3516):

- The optimiser asks `SsaFunction::is_observed_by_unseen_call`, which counts
  every version the merge brings to the call, so the store stays.
- W211, W214 and W220 ask `SsaFunction::is_apparently_read_by_unseen_call`. A
  merge placed only for the call is no read there, so the store is reported,
  unless the call names the variable (`other q`) or runs a procedure whose
  `upvar` alias the call does not place.

## Related

- [frame-effect-summaries.md](frame-effect-summaries.md) — what a *known*
  callee does to its caller's frame.
- [cfg-ssa-fact-model.md](cfg-ssa-fact-model.md) — markers, clobbers and the
  existence rung.
- [precision-limitations.md](precision-limitations.md)
- KCS: [O109](../../kcs/codes/kcs-optimisation-o109-dead-store.md),
  [O126](../../kcs/codes/kcs-optimisation-o126-unused-variable-removal.md).
