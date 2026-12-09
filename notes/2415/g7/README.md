# #2415 — group 7 replay on current rust (2026-12-08)

Baseline `pair.py --tcl bin/tcl-ci-base-2262 *.tcl` (origin/rust 79857da25, baseline-79857da2.txt):
exact, no-else, in-proc, two-calls and twice differ on all five releases (e.g. exact: original `yes 2`,
rewrite `no 1`). catch-header (`if {[catch {bump n} msg]}`) differs on 8.5–9.1 (original `err foo`, rewrite
`foo`; 8.4 agrees) — the protected-body gap C51. Controls agree: elseif, ctl-while, ctl-peek, ctl-output-only.

## Fix on 6ece234d3 (wt-2415, branch g7-2415), 2026-12-09

The root cause is in `cfg_builder/mod.rs`. A statement whose words call an upvar callee records the cell in
`alias_observed_vars` (`record_alias_observed`), so O109 keeps the store ahead of it. A condition
(`condition_out_vars`) took the callee's upvar defs as plain defs and never recorded the observation. The fix
has two parts:

- `condition_out_vars` extends `alias_observed_vars` with the upvar defs;
- `upvar_effects_from_commands` walks `EvaluatedCommandSubstitutions::all_commands()` (in-frame script
  words, such as a `catch` body, included) at all four callers. This also fixes catch-header, the C51 case.

Red first (`cargo test -p tcl-cli --test value_transfers_cli opt_keeps_the_store_an_upvar_callee_reads_in_a_condition`
with `git apply -R 2415-fix.patch`): exit 101, `tclsh8.4: left: Some((true, "yes\n2\n")) right: Some((false, ""))`
(red.txt; the rewrite drops `set n 1`). Green with the fix: `test result: ok. 1 passed` (green.txt).

Pairs with the fixed debug build (`pair.py --tcl tcl-fix-2415-debug`):
- this directory's 12 programs: 60/60 SAME;
- repros/*.tcl: 35/35 SAME (pairs-repros-fixed.txt).
The base differed on exact, no-else, in-proc, two-calls and twice (all five releases) and on catch-header
(8.5–9.1).

CLI diag (`tcl_probe.py diag --require-fresh --show-suppressed --dialect tcl8.6 --dialect tcl9.0`):
0 diagnostics on the repros (probe-diag-fixed.txt). The defect is a rewrite only.

`cargo test -p tcl-compiler`: 69 test binaries, 10527 passed, 0 failed.

### Moved onto origin/rust c15ee09e0 (2026-12-09)

The worktree was fast-forwarded with `git merge --ff-only --autostash origin/rust` (this brings in #2262's
`push_embedded_control_effects`, which reaches `record_alias_observed` and `embedded_subst_extras`, both fixed
here). Everything was rerun there.

- Red (`git apply -R 2415-fix.patch`): exit 101, `left: Some((true, "yes\n2\n")) right: Some((false, ""))` (red.txt).
- Green: `test result: ok. 1 passed`, exit 0 (green.txt).
- Pairs with the fresh debug build, over this directory's 12 programs plus repros/*.tcl: 95/95 SAME
  (pairs-fixed-c15ee09e0.txt).

### Suites, gates and PR (head ca5101666 on c15ee09e0)

- `cargo test -p tcl-compiler`: 69 test binaries, 10528 passed, 0 failed (exit=0).
- `cargo test -p tcl-cli`: 19 test binaries, 354 passed, 0 failed (exit=0).
- `make rust-check`: exit=0. `make prep-pr`: exit=0.
- The first compiler-suite attempt on c15ee09e0 failed to link: the disk was full (`ld terminated with signal 7`,
  `No space left on device`). The ff to c15ee09e0 bumped serde from 1.0.229 to 1.0.230, so every serde-dependent
  crate got new hash dirs beside the old ones. The pre-ff hash dirs of serde dependents (`cargo tree -i
  serde/serde_core/serde_derive`) were deleted, 38 GB in total, and the suite re-ran from scratch to the result
  above.
- Commit ca510166609ec8ed8f29fd0e673292029fd0dc24, pushed as claude/group7-2415.
- PR https://github.com/bitwisecook/tcl-lsp/pull/2869, subscribed. A corpus with `ci` pair builds is running.

## Corpus (2026-12-09)

`corpus-c15ee09e0.txt`: 2118 files; `tcl opt` 0 differ; `tcl diag` 2 differ, both losing a false W210:

- `zip/decode.tcl:655` `fd`: `LocateEndCore $path fd` (callee `upvar 1 $fdv fd; set fd [open …]`) inside `catch` in an `if` condition: the issue's shape. `repros/corpus-zip-locateend.tcl`: base `6:15 W210`, fix none; tclsh 8.4.20/8.5.19/8.6.18/9.0.5/9.1.0 print `1 boom` (fd set).
- `pt/pt_peg_from_peg.tcl:83` `ei`/`ec`: `set fail [catch {set ast [$i parse $c]} msg]`; a computed command in the catch body may set any caller variable, as rust already treats `set r [$i parse x]`. `repros/corpus-catch-computed.tcl`: base `3:10 W210`, fix none; `repros/corpus-catch-computed-runtime.tcl` prints `hi` on all five.

Posted: https://github.com/bitwisecook/tcl-lsp/pull/2869#issuecomment-7542094562; PR body corpus line updated.
