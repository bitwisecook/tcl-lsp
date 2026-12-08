# #2390 — group 8

Base: `rust` 79857da2. Branch `claude/adoring-planck-olsw6e-2390`.
Fresh debug binaries built in the worktree (`source scripts/dev/agent-build-env.sh; cargo build -p tcl-cli -p tcl-lsp-server`).
Interpreters: `make ensure-tcl-deps` → tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (`~/.local/bin`).

## Reproduction (before)

Differential runner: for each file and release, `tcl opt FILE --profile full --dialect tclX.Y`, then the original and
the rewrite under the pinned tclsh; `(stdout, first stderr line, exit)` compared. Full table: `before-optdiff.txt`.

| program | tclsh 8.4–9.1 | `tcl opt` rewrite |
| --- | --- | --- |
| `unset.tcl` (issue repro 1) `proc p {} {set y $undefined; return foo}` | `can't read "undefined"`, exit 1 | `puts foo`, prints foo (O103) |
| `div.tcl`, `divarg.tcl` (issue repros 2, 3) | `divide by zero` | unchanged, MATCH (fixed by de1eac1cb) |
| `incrarg.tcl` `proc p {a} {incr a; return foo}; puts [p nope]` | `expected integer but got "nope"` | `puts foo` |
| `callee.tcl` `proc mb {x} {incr x}; proc c {} {mb foo; return 0}` | `expected integer but got "foo"` | `puts 0` |
| `adj1.tcl` `string index abc $a` with `bogus` | `bad index "bogus"…` | `puts foo` |
| `adj4.tcl` `if {$undefined}` | `can't read "undefined"` | `puts foo` |
| `adj5.tcl` `set y [string length $undefined]` | `can't read "undefined"` | `puts foo` |
| `adj6.tcl` `set x [expr {$undef2 * 0}]; return 7` | `can't read "undef2"` | `puts 7` |

`maybe.tcl`, `unsetparam.tcl`, `adj3.tcl`, `adj7.tcl`, `ctl1.tcl` matched before and after (controls).

## Cause

O103's two paths (the summary's seedless constant and the argument-sensitive re-run) read the callee's exits through
`interprocedural::exit_value`, which takes `RunCompletion::is_decided()` as the proof that a call reaches them. The run
recorded only certain raises and undecided module calls: a statement it could not evaluate (a declined route, an
unbound read) counted as completing. Neither exit-reading run computed the existence rung, so a read of an unbound
variable was never visible. A call that defines nothing was not re-run at all, so its raise went unseen. A
complexity-guarded procedure's literal `return` shape was still a constant.

## Fix (shared owner: the solver's exit-reading run)

- `RunCompletion::unproven`: in a run that reads exits, each statement must be proved to complete — a certain raise,
  or every substituted (not quoted, not name-only) read bound as a scalar by the existence rung and either a decided
  re-run of the module procedure it calls, a plain local store of a literal or bound read, or every value it defines
  exact. Each branch must be decided with bound reads; each `return` word must read only bound scalars and substitute
  no command. `is_decided()` requires the set empty, so `exit_value` and the transfer re-run's `decided` both use it.
- The seedless run and O103's re-run now compute the existence rung (`ExistenceEntry::of_procedure`).
- `procedure_answer` re-runs a call that defines nothing in an exit-reading run, to decide its completion.
- A procedure no run could read keeps a shape constant only where `ProcSummary::completes` holds.

## Regression

`rust/tcl-cli/tests/value_transfers_cli.rs::opt_folds_no_call_whose_callee_may_raise_before_its_return` (product
surface `tcl opt`, tclsh 8.4–9.1). Red on the base: `red.log` (tclsh8.4: original `(false, "")`, rewrite
`(true, "foo\n")`). Green with the fix (76.9 s, debug).

## Separate finding

C147: O100 caller-uniform seeding reads a quoted argument's raw spelling (`o100q3.tcl`, `o100q4.tcl`, `adj2.tcl`).
Queued with #2386.
