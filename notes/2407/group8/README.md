# #2407: a procedure that calls one defined after it has no transfer summary

Verdict: **precision limit, reproduced. Not a correctness bug.** The original and the optimised program print the same on 8.4 to 9.1; only the fold is lost.

Environment:
- Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339 (`tcl 0.1.0+g709c27f2.dirty`, an ancestor of origin/rust cbf5aa4a2c; the commits in between do not touch the files below).
- Line numbers are origin/rust.
- Nothing was built or run beyond the prebuilt binary.

## (a) Reproduction

The repro files are in /tmp/claude-0/s/288839587561/scratchpad/repro/.

i2407.tcl:
```
proc twice {name} {upvar 1 $name w; bump w; bump w}
proc bump {name} {upvar 1 $name v; incr v}
proc c {} {set x 0; twice x; return $x}
```
- `tcl-2339 explore i2407.tcl --json` gives `::bump transfer: present`, `::c transfer: None`, `::twice transfer: None`.
- `tcl-2339 explore i2407.tcl --show cfg --text --no-colour` shows `call <unseen-call>` twice in `::twice`, one for each `bump w`.
- `tcl-2339 explore i2407.tcl --show sccp --text --no-colour` shows `x#2 = overdefined`.
- Control i2407ctl.tcl, with `bump` defined first, shows `x#2 = const(2)`.

## (b) Classification and differential

`optdiff.py --tcl tcl-2339 --show-opt di2407.tcl di2407ctl.tcl` (both files are the above plus `puts [c]`):
- di2407.tcl gives MATCH on all five releases (`2\n`), and the rewrite keeps `puts [c]` (codes O100 only).
- di2407ctl.tcl gives MATCH on all five releases, and the rewrite is `puts 2` (O100 and O103).

The forward-defined callee is sound; it only loses precision.

## (c) Root cause

The per-procedure CFG is built in `build_cfg_inner_with_context`, rust/tcl-compiler/src/cfg_builder/mod.rs, around lines 3642–3671. Its entry command bindings are `top_timeline.entry_after(proc.span, command_bindings)` (:3646; `SourceBindingTimeline::entry_after` is at rust/tcl-compiler/src/command_binding.rs:2013). That is the join of source snapshots from the procedure's *definition* onward, and at `twice`'s definition `bump` is unbound.

`call_is_unseen` (:928) then calls `head_is_unseen` (:1191), which uses `bindings_before_call` (:720). That marks `bump w` as `SyntheticMarker::UnseenCall`.

In rust/tcl-compiler/src/interprocedural/transfer.rs, `statement_calls` (:1110) returns None for that marker, so `twice` has no summary. `c` calls a barrier and drops out in `summarise`'s barrier loop.

A body actually runs only when invoked. The shared owner of "where the load may first run each procedure" is `EagerInvocations::may_run_from` (rust/tcl-compiler/src/interprocedural/eager.rs:167). `DefinitionReach` (:177, `of` at :185) and `definition_points` (:229) already exist. The CFG builder does not consult them.

## (d) Proposed fix (diff: /tmp/claude-0/s/288839587561/scratchpad/triage/2407.diff, 250 lines)

- eager.rs: add `DefinitionReach::body_runs_after(qname, definition) -> u32`:
  - It returns the definition itself if the definition is not one the load surely runs, which includes duplicate, nested and conditional definitions.
  - Otherwise it returns `definition.max(may_run_from - 1)`.
  - It returns `u32::MAX` when only a callback runs the procedure.
- command_binding.rs: `entry_after(after: u32, …)` takes a position instead of a span; `partition_point(|(start, _)| *start <= after)`.
- cfg_builder/mod.rs: build one `DefinitionReach` per CFG build and read each body's entry bindings from `body_runs_after`. The new `body_entry_reach` returns None, which keeps today's rule, when the module has any trace (dynamic or static, command or variable) or `rebinds_builtins()`. The eager walk sees neither trace callbacks nor the code a rebound builtin's typed statement runs.
- Docs: rewrite the precision-limitations.md §"Open — a procedure that calls one defined after it…" (:309) to describe the residual cases.

Tests, red on origin/rust and green with the fix:
- cfg_builder/mod.rs `a_forward_call_in_a_body_the_load_runs_later_is_named`:
  - Five layouts with no `<unseen-call>`.
  - Six layouts that must keep it: the load calls `twice` early, calls `c` early, `eval $script` runs early, a conditional definition, a trace, and `proc incr`.
- tcl-cli/tests/value_transfers_cli.rs `opt_folds_through_a_call_to_a_procedure_defined_later`: `tcl opt` gives `puts 2` on every release, and tclsh 8.4 to 9.1 print `2` for both programs.
- Manual: `tcl explore i2407.tcl --show sccp` should go from `x#2 = overdefined` to `const(2)`, and `optdiff` on di2407.tcl should show O103 and `puts 2`.

## (e) Risks and likely churn

- Soundness rests entirely on EagerInvocations: if it under-reports an early run, a body reads bindings it never sees at runtime. Known gaps, not verified against the diff:
  1. Callbacks that `update` / `vwait` run *during* the load. The eager.rs module doc says "a callback a command stores runs after the load", and there is no registry event-loop fact. ev2407.tcl, which calls `after 0 {catch c}; update` before `proc bump`, MATCHes today. With the diff, `twice` would read the end-of-load bindings, which is still fine for `puts [c]` but would be wrong for a fold made inside the callback script. Untested.
  2. Code that runs when no command word names it: a `chan push` transform, an `unknown` handler, or a `package require` / `source` load. These are only covered if EagerInvocations treats them as "unnamed runs", and I could not confirm that for all of them.
- Cost: one extra `DefinitionReach::of` walk of the whole module per CFG build, which includes LSP re-analysis on every edit. It is not measured.
- Churn: any CFG or explore test or snapshot that expects `<unseen-call>` for a forward call in an untraced, non-rebinding module. Tests asserting no summary under mutual recursion (transfer.rs tests) may flip. I did not locate any specific one by grep.
- Interplay with #2408: `body_entry_reach` gates on module-wide `rebinds_builtins()`. If the #2408 fix lands, that gate could later narrow the same way, but it does not have to.
- The 2407 diff conflicts textually with 2332.diff (same insertion point at value_transfers_cli.rs:1610). Each applies on its own to origin/rust cbf5aa4a2c, and 2407 plus 2408 stack cleanly.
