# #2408: a module that rebinds any builtin summarises no procedure

Verdict: **precision limit, reproduced. Not a correctness bug.** The original and the optimised program print the same on 8.4 to 9.1; only folds are lost.

Environment:
- Binary: /tmp/claude-0/s/288839587561/scratchpad/bin/tcl-2339 (`tcl 0.1.0+g709c27f2.dirty`, an ancestor of origin/rust cbf5aa4a2c; the commits in between do not touch the files below).
- Line numbers are origin/rust.
- Nothing was built (disk constraint), so the new tests have not been run.

## (a) Reproduction

The repro files are in /tmp/claude-0/s/288839587561/scratchpad/repro/.

i2408.tcl:
```
proc incr {args} {puts "shadowed"; return 0}
proc bump {name} {upvar 1 $name v; set v [expr {$v + 1}]}
proc c {} {set x 0; bump x; return $x}
```

| File | `explore --json` transfer | `explore --show sccp` |
|---|---|---|
| i2408.tcl | `::bump`, `::c` and `::incr` all None | `x#2 = overdefined` |
| i2408ctl.tcl (no `proc incr`) | `::bump` and `::c` present | `x#2 = const(1)` |
| i2408dyn.tcl (`set old incr; rename $old {}`) | None | `x#2 = overdefined` (correctly) |

Neither `bump` nor `c` names `incr`; the CFG of `bump` contains `upvar`, `set` and `expr` only.

## (b) Classification and differential

`optdiff.py --tcl tcl-2339 [--show-opt] di2408.tcl di2408ctl.tcl di2408user.tcl di2408two.tcl`:

| File | Result | Output | Rewrite |
|---|---|---|---|
| di2408.tcl (above plus `puts [c]`) | MATCH on 8.4–9.1 | `1` | keeps `puts [c]` (O100 only) |
| di2408ctl.tcl | MATCH on 8.4–9.1 | `1` | `puts [c]` becomes `puts 1` (O103) |
| di2408user.tcl (adds `proc user {} {set y 0; incr y; return $y}` and `puts "[c] [user]"`) | MATCH on 8.4–9.1 | `shadowed\n1 0` | — |
| di2408two.tcl (same, as `puts [c]` then `puts [user]`) | MATCH on 8.4–9.1 | `1\nshadowed\n0` | no fold today |

di2408two.tcl is the CLI test's witness. `user` is the procedure that must *stay* unfolded.

## (c) Root cause

There is one module-wide gate: `ModuleCommandMutations::rebinds_builtins()` (rust/tcl-compiler/src/command_binding.rs:4774). It is true when any builtin name is shadowed, renamed or aliased, or when a rebinding subject is unnameable. It is applied in three places:
- `ModuleProcedures::summarise` (rust/tcl-compiler/src/interprocedural/transfer.rs:870): `if inputs.mutations.rebinds_builtins() { return; }`, so no procedure gets a summary.
- `ModuleProcedures::return_elements` (transfer.rs:470).
- `LatticeDriver::may_name_a_summary` (rust/tcl-compiler/src/value_transfer.rs:1401), the memo-soundness twin of summarise's early return.

The gate exists because lowering ignores bindings. With `proc incr` in the module, `explore --show cfg` still shows `::user`'s `incr y` as a typed `Incr` statement, so a summary built from it would be wrong. But a procedure whose typed-lowering inventory names no rebound builtin is unaffected, and the module-wide answer throws that precision away.

Not verified without a build: the per-head frame detectors on rust. Those are `upvar_info.rs` `walk_stmt` (around line 616) and `global_write_info.rs` `script_invokes_unknown_binding` (:426), both using `target_resolution_may_be_unknown`, command_binding.rs:1349. Under the proposed fix it does not matter, because any procedure naming a rebound builtin is barred before their output is read.

## (d) Proposed fix (diff: /tmp/claude-0/s/288839587561/scratchpad/triage/2408.diff, 304 lines)

The rule becomes per procedure, at the shared owner, and stays registry-driven with no token scan.

command_binding.rs adds two queries next to `rebinds_builtins`:
- `rebinds_builtin(name)`: per name. The module rebinds some builtin exactly when it rebinds one this answers for.
- `rebinds_an_unnamed_builtin()`: an unnameable subject, or a rebound `::tcl::mathfunc::*`, detected with the registry's `tcl_registry::mathfunc::is_in_mathfunc_namespace`. `expr` reaches a math function with no command word, so this case keeps the module-wide refusal.

transfer.rs:
- `summarise` returns early only on `rebinds_an_unnamed_builtin()`.
- `local_calls` returns None (a barrier) when `!typed_heads_stand(cfg, mutations)`. That function reads the CFG's own typed-lowering inventory: `cfg::Function::command_binding_sites` plus the `AssignExpr.command_binding` fused `expr`. Each entry is checked by source name *and* by lowered identity, so an alias onto a rebound builtin is caught.
- `callee()` makes any head that `rebinds_builtin` a barrier. That covers call heads, nested substitutions and lifted return/branch calls.
- Callers of a barred procedure drop out through the existing barrier loop.
- `return_elements`: in a rebinding module, it answers only for procedures that have a summary.

value_transfer.rs: `may_name_a_summary` uses `rebinds_an_unnamed_builtin()`, matching summarise's new early return.

Docs: precision-limitations.md §"Open — a module that rebinds any builtin…" (:362) is rewritten as "Open — a rebinding no command word names summarises no procedure".

Tests, red on origin/rust and green with the fix:
- transfer.rs `a_rebound_builtin_bars_only_the_procedures_naming_it`:
  - With `proc incr`: `::bump` and `::c` are summarised; `::user` (typed `incr y`), `::nested` (`set z [incr y]`) and `::via` (calls `user`) are not.
  - With `proc expr`: `::keep` is summarised; `::bump` (fused `[expr …]`) and `::c` are barred.
  - `rename $old {}` and `proc ::tcl::mathfunc::abs` still give no summaries.
- value_transfers_cli.rs `opt_folds_a_caller_where_the_module_shadows_a_builtin_it_does_not_name`: `tcl opt` gives `puts 1` and keeps `puts [user]` on every release, and tclsh 8.4–9.1 print `1\nshadowed\n0` for both programs.
- Manual:
  - `tcl explore i2408.tcl --show sccp` should go from overdefined to `const(1)`, with `::bump`, `::c` and `::incr` transfers present.
  - i2408dyn.tcl should stay overdefined.

## (e) Risks and likely churn

- The new rule only widens. For a module where `rebinds_builtins()` is false, every new check is false, so there is no behaviour change and no expected churn there. For rebinding modules, summaries and return-element types appear: expect explorer or snapshot changes and new O103 folds. No existing test asserts the module-wide absence; I checked transfer.rs tests and value_transfers_cli.rs by grep.
- What the per-procedure gate cannot see is a builtin reached *through another builtin's implementation*, for example Tcl-library procs autoloaded via a rebound `unknown`, or `parray` calling a shadowed `array`. The old gate refused all summaries there. The same route is *already* miscompiled locally by O100 today, without summaries, so this is not new exposure (see below).
- `rebinds_builtin` deliberately mirrors `rebinds_builtins` and ignores the import-shadowed namespaces that `observed_binding_is_the_builtin` also checks, to keep the change strictly widening. Using the stricter query instead would newly bar procedures in modules with globbed `namespace import`.
- Cost: one walk of each CFG's binding sites and statements per procedure at the deep tier, with a `names.is_empty()` short-circuit. Negligible.
- The #2407 diff's `body_entry_reach` still gates on `rebinds_builtins()`; the two are independent. 2408 stacks cleanly on either 2332 or 2407.

Side findings: pre-existing, outside #2408, not filed. Both are optdiff DIFFs on the current binary.
- `/tmp/claude-0/s/288839587561/scratchpad/repro/mf2408.tcl`: a user math function `proc ::tcl::mathfunc::poke {x} {uplevel 1 {set y 99}; return $x}` used in `set z [expr {poke(1)}]`. On 8.5–9.0, orig prints `99` and opt prints `1` (O100/O103). `word_subst::collect_expr_node` does not treat `ExprNode::Call` as a call.
- `/tmp/claude-0/s/288839587561/scratchpad/repro/unk2408.tcl`: `rename unknown _unknown; proc unknown …` plus `parray a` inside a procedure. On 8.6 and 9.0, orig prints `99` and opt prints `1` (O100).
