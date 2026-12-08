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
- `LatticeDriver::probe_completion` answers `Probed::Normal` for an `expr` statement whose every outcome is `TCL_OK`,
  which proves an implicit-return tail such as `proc double {n} { expr {$n * 2} }`.

## Suite iterations

1. `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler` (log `2390-compiler.log`): lib `6989 passed; 4 failed`.
   `o103_folds_implicit_return_proc_cmd_subst`, `o103_folds_variadic_args_proc_ignoring_trailing_args`,
   `o103_still_folds_unrelated_proc_despite_unrelated_rename_elsewhere`, `fp_opt_07_pure_user_proc_rhs_is_folded_not_deleted`:
   each callee ends in a bare `expr {…}` that defines nothing, so the proof had no evidence it completes. Fixed by the
   `Probed::Normal` answer above (not by loosening the proof).
2. Rerun after the fix (log `2390-compiler2.log`): lib `6993 passed; 0 failed; 2 ignored`; then
   `tests/value_transfer_witnesses.rs` `171 passed; 4 failed`: `a_call_that_cannot_complete_is_a_raise`,
   `an_embedded_call_applies_its_summary`, `bump_decides_through_both_o103_paths` (each through
   `proc bump {name {by 1}} {upvar 1 $name v; incr v $by}`) and `the_argument_sensitive_rerun_runs_the_callees_loop`
   (`for {set i 0} {$i < $n} {incr i} {incr t 2}`). Instrumented `tcl opt` (temporary `DBG2390` eprintln, removed):
   the `upvar` call has no route, so no evidence proved it, and inside the enumerated loop the lattice holds the
   body's values widened while the exact run is the enumeration's. Three proof sources added, none loosening the rule:
   - `call_defs` records `completed_normally` when every validated outcome of the command's route is `TCL_OK`
     (generalises the re-run flag).
   - `LatticeDriver::link_completes`: `upvar` with a literal `1`/`#0` level and alias pairs, each other name exact and
     unqualified, each local a plain name that is unbound there or a caller place the run links on entry
     (`existence_linked` from `CallerPlaces`). The conditions are the tclsh 8.4–9.1 error table in
     `upvar-errors.txt`.
   - `EnumeratedLoop::completes`; `sccp_in_module` drops unproven sites inside a loop the solver ran to a normal exit.
3. Full rerun with `--no-fail-fast` on `rust` ad097fb3 (log `2390-compiler3.log`): every integration binary green;
   lib `6992 passed; 2 failed`: `o103_does_not_fold_recursive_or_loop_proc` and
   `return_expr_does_not_fold_stale_pre_loop_constant` now fold `[::sum {1 2 3}]` to 6 and `[::f]` to 3. Both are
   correct (`after/loop4.tcl`, `after/loop5.tcl` MATCH on 8.4–9.1): the re-run now computes existence, so the
   `foreach` enumeration has a start state, and its normal exit proves the loop. Renamed to
   `o103_folds_loop_proc_to_what_the_loop_leaves` and
   `return_expr_folds_what_the_loop_leaves_not_the_pre_loop_constant`; each asserts the fold is the loop's value and
   never the stale pre-loop constant. Lib rerun: `6994 passed; 0 failed; 2 ignored`.
4. `cargo test -p tcl-cli --no-fail-fast` (log `2390-cli.log`): `opt_folds_no_call_whose_callee_may_raise_before_its_return`
   failed on its new kept case `proc b {m} {set v 0; upvar 1 $m v; incr v}` (tclsh: `variable "v" already exists`;
   rewrite `puts 5`). The frame analysis links `v` as a caller place on entry although the body writes it first, and
   the link proof trusted that. `link_completes` now also requires the version live at the `upvar` to be the entry's
   (`unwritten_before`). `after/upv7.tcl` MATCH on 8.4–9.1 after; DIFF on the base (below).

## Base versus fix (all repros)

`base-ad097fb3-optdiff.txt`: product changes stashed, `tcl` rebuilt on `rust` ad097fb3, every file in `2390/`,
`2390b/` (here `after/`) and `2394/` run through the differential runner. DIFF on the base: adj1, adj2, adj2b, adj4,
adj5, adj6, callee, code, incrarg, nested, o100q3, o100q4, prior, qualified, ret5, unset, upv7.
`fix-optdiff.txt` (fix rebuilt): DIFF only adj2, o100q3, o100q4 (C147), code, nested (#2394's route path), ret5
(#2134). #2394's `prior.tcl` and `qualified.tcl` are red on the base and fixed here.

## Extra probes (after)

`2390b/impl1-4.tcl` (implicit `expr` tails, raising and not) and `2390b/ret1-7.tcl` (raising `return [expr …]`,
bad index in `return`, raising callee of a callee, non-boolean `if`): all MATCH on 8.4–9.1 except `ret5.tcl`, whose
difference is a caller hidden inside `catch {puts [p maybe]}` and O100 single-visible-caller seeding (recorded as
#2134 evidence, `notes/2134/group8`); `ret6.tcl`/`ret7.tcl` (same program with the caller visible) MATCH, and the
proof declines `[p maybe]`.
`loop2.tcl`, `loop3.tcl` (a raising pass in an enumerated loop) and `upv1-6.tcl` (`upvar` into `::nosuch::`, onto an
existing local, `upvar 2`, element-like local, positive case, same-body existing local): all MATCH on 8.4–9.1;
`upv5.tcl` folds `[p]` to 2 (O103).

## Regression

`rust/tcl-cli/tests/value_transfers_cli.rs::opt_folds_no_call_whose_callee_may_raise_before_its_return` (product
surface `tcl opt`, tclsh 8.4–9.1). Red on the base: `red.log` (tclsh8.4: original `(false, "")`, rewrite
`(true, "foo\n")`). Green with the fix (76.9 s, debug).

## Separate finding

C147: O100 caller-uniform seeding reads a quoted argument's raw spelling (`o100q3.tcl`, `o100q4.tcl`, `adj2.tcl`).
Queued with #2386.

## Gates and PR

- After the suites, `make rust-check` failed on `clippy::too_many_lines` (`solve` 102/100,
  `sccp_process_statements` 130/100). The proof's construction and recording moved into `NormalProof::ahead` and
  `NormalProof::record`, the raise probe into `evaluated_where_raises_end`, and the linked set onto `ExistenceRun`. The
  `expr` normal probe now sets the driver's `completed_normally` flag (the `Probed` enum is gone). Re-verified:
  `cargo test -p tcl-compiler --lib` 6997 passed; `--test value_transfer_witnesses` 175 passed; `cargo test -p tcl-cli
  --test value_transfers_cli` 44 passed.
- Full suites before the refactor (rust ad097fb3): `cargo test -p tcl-compiler --no-fail-fast` 10522 passed, 0 failed
  (`2390-compiler4.log`); `cargo test -p tcl-cli --no-fail-fast` 349 passed, 0 failed (`2390-cli2.log`).
- Rebased on `rust` a44291bb. `make rust-check` exit 0 (`/tmp/rust-check-claude-adoring-planck-olsw6e-2390.log`);
  `make prep-pr` exit 0 (`/tmp/prep-pr-claude-adoring-planck-olsw6e-2390.log`).
- Commit 3c737848; PR https://github.com/bitwisecook/tcl-lsp/pull/2825.
