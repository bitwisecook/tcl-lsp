# Validation of #2914 / PR #3088 (chunk 01) at rust ec039233

**Verdict: PARTIAL.** The fix does what it claims. The recorded replay reproduces exactly, and 25 new top-level fixtures flip from masked to W210 with no regression among the upvar, uplevel and global setters I tried. But the fix newly exposes an older false-positive class in opaque modules, and several neighbouring false negatives remain. All of those predate #3088. The new false positives are real, so I am not calling this a clean PASS.

## Binaries (not rebuilt, worktree not moved)
| Binary | mtime (UTC) | Note |
| --- | --- | --- |
| `/home/user/rc/target/debug/tcl` | 2026-12-17 13:00:15 | rust `e8bf0787`, contains `ec039233`; tcl-probe reports `stale:false` |
| `/home/user/rc/target/debug/tcl-lsp-server` | 2026-12-17 13:00:15 | same build |
| `~/.local/bin/tclsh8.4` through `tclsh9.1` | | ground truth |
| baseline `/tmp/claude-0/s/252694261972/scratchpad/base-target/debug/tcl` | 2026-12-17 13:05:48 | I built this from worktree `/tmp/claude-0/s/252694261972/scratchpad/base-c3039519` at `c3039519` (first parent of `ec039233`, so just before #3088). CLI only. |
| older `/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072` | 2026-12-16 23:08:43 | `d457b2d0`, CLI only |

`--require-fresh` was not used. Positions: CLI is 1-based line:col. LSP is 0-based, and `results.json` records both under explicit keys. The LSP ran in a private workspace per fixture, with `--settle` and `--language-id tclX.Y`.

## Part 1: recorded 9 fixtures x 5 dialects (CLI, settled LSP, tclsh) (`part1-recorded.json`)
- 45/45 CLI and LSP rows agree, with positions matching after the 0/1-based shift.
- 40 rows are TP, with W210 at the `$absent` read in all 8 positive fixtures on all 5 dialects.
- 5 rows are the `computed-definer` control: silent, as the chunk says, and tclsh errors. By ground truth these are FN, but they are the intended conservative result.
- tclsh 8.4, 8.5, 8.6, 9.0 and 9.1: all 45 runs exit 1 with `can't read "absent"`.

Counts match the chunk's claims.

## Part 2: new controls (`results.json`, `fx/`, `gen.py`, `run.py`)
There are 257 fixtures x 5 dialects = 1285 rows. Each row has a CLI result, a tclsh result and a classification. The 514 LSP rows (8.6 and 9.1) have 0 CLI/LSP disagreements, and all classes are identical.

Fixture mix:
- 81 positive in-proc fixtures: 9 opacity makers x 9 definers (`proc`, `namespace eval` proc, `::ns::Make`, proc in `if`, proc in `if` on `info commands`, `interp alias`, TclOO, literal `apply`, computed-name `apply`).
- 27 positive top-level fixtures (9 makers x {proc, nseval, alias}).
- 16 positive shape fixtures and 7 redefine fixtures.
- 24 `neg_*` negatives with the read inside a proc.
- 18 `negtop_*` negatives with a global read.
- 42 setter fixtures (upvar, uplevel, global, `::`, `namespace upvar` and so on).
- 42 `adv_*` adversarial fixtures.

The 9 opacity makers are `package require` of a known package (tcltest, http) and of an unknown one, glob and exact `namespace import`, a tcltest import, `source` of a computed path, `eval` of a computed script, and `uplevel #0` of a computed script.

tclsh classification: `read-absent` means W210 expected, `ok` means W210 would be an FP, and `other-error` means indeterminate (IND). IND rows are excluded from the totals below. There are 64 of them, from `oo::class` and `apply` missing on 8.4 or 8.5, and `dict` and `namespace upvar` missing on 8.4.

| | TP | TN | FP | FN | IND |
| --- | --- | --- | --- | --- | --- |
| ec039233 CLI (1285 rows) | 595 | 375 | 126 | 125 | 64 |
| ec039233 LSP (514 rows) | 254 | 156 | 54 | 50 | 0 |
| baseline `c3039519` CLI (1285 rows) | 470 | 415 | 86 | 250 | 64 |

Baseline to ec039233 transitions: FN to TP 125 rows (25 fixtures: every `pos_<opacity>_<definer>_top` for all 6 package and import makers, plus `pos_global_var_topread`, `adv_*proc_then_unseen_after_read` and `adv_*proc_with_catch_call`), TN to FP 40 rows (8 fixtures, below), IND-silent to IND-flagged 5 rows (non-issue). Everything else is unchanged. **In-proc positives were never masked at baseline.** All 369 in-proc TP rows were already TP, so only the top-level-read fixtures discriminate this fix. The "read inside a procedure" shape in the task exercises no part of the fix.

### What the fix does well
- All 25 newly fixed fixtures are TP on all 5 dialects, in the CLI and in both LSP dialects.
- The 18 `negtop_*` unseen controls (computed name, `[set cmd]`, renamed or aliased `proc`, computed alias target, computed-name `apply`, TclOO method setting `#0`) all stay silent. These are the real "genuinely unseen call" controls, and the fix preserves them.
- None of the 42 setter fixtures (upvar 1, uplevel 1, uplevel #0, upvar #0, `global`, `::absent`, `variable`, array and dict setters) became FP, with `package require`, glob import or no opacity. The same holds for `adv_*alias_to_set`, `alias_to_proc_setter`, `nsupvar_setter`, `ns_variable_proc_setter` and `while_setter`. The fix does not create false W210 where the later proc really sets the variable through upvar or uplevel.

## Problems

### P-A. NEW false positive, exposed by the fix. In scope (same path), new behaviour, older root cause
A literal `proc` whose body sets the global through a computed command or an `eval` of computed code is now reported, but only in an opaque module.

Repro, `fx/min/fp5_pkg_deep_computed_cmd_in_proc_body.tcl` (and `fp6_pkg_deep_eval_in_proc_body.tcl`):
```
package require tcltest
set ::c uplevel
proc Make {args} {$::c #0 {set absent 1}}
Make new
puts $absent        ;# 4:... tclsh 8.6 and 9.1 exit 0; ec039233 W210 (FP) on all 5 dialects, CLI and LSP
```
- c039519 and `d457b2d0`: silent. The masking hid the FP.
- Without the `package require` line, c039519 and `d457b2d0` already give the same W210 FP (`fp5_deep_computed_cmd_in_proc_body.tcl`).
- So the analyser never summarised a proc body's computed effects at the call site. The fix makes opaque modules behave like non-opaque ones. Affected fixtures: `adv_{pkgknown,importglob,tcltestimport}_deep_{computed_cmd,eval}_in_body`, 6 fixtures x 5 dialects.

### P-B. Same class, in-proc, computed definer under opacity. Outside the fix's scope, new in the baseline diff but older root cause
```
package require tcltest
rename proc ::saved
interp alias {} [string trim { proc }] {} ::saved
proc Make {args} {uplevel 1 {set absent 1}}
proc run {} {Make new; puts $absent}
run        ;# tclsh rc 0; ec039233 W210 (FP); c039519 silent
```
- This is `fp4_renamedproc_pkg_tcl_opaque.tcl`.
- Without the package line, c039519 and `d457b2d0` also report it.
- The chunk's own computed-definer control (top-level read) stays silent, confirmed by `negtop_*_renamedproc`.

### P-C. Older false positive, outside scope: unseen calls inside a proc never taint that proc's locals
- Counted in the 86 FP rows identical at baseline (the `neg_*` group; 21 fixtures x about 4-5 dialects, including `none` opacity).
- Minimal repros: `fp2_computed_set_inproc.tcl` and `fp1_computed_call_sets_caller_local.tcl`.
```
proc run {} {set cmd set; $cmd absent 1; puts $absent}
run        ;# tclsh 8.6 and 9.1 rc 0; every analyser build (ec039233, c039519, d457b2d0) W210
```
- A literal `eval {set absent 1}` in a proc is silent. This is the in-proc analogue of the computed-name negative control. The control only holds at top level.

### P-D. Older false negatives, outside scope (125 rows, all unchanged from baseline)
1. A top-level read after a computed top-level `eval`, `uplevel #0` or `source` is silent (9 fixtures, 45 rows, `fn1_eval_top.tcl`). Without any proc, c039519 and `d457b2d0` are silent too. This is defensible conservatism, because the computed script could set the global. But the task listed these makers as positives. Reads inside a proc stay TP.
2. Redefining a proc kills W210 (`pos_redefine_*`, 7 fixtures, 35 rows). `fn2_redefine.tcl`:
   ```
   proc Make {} {return a}
   proc Make {} {return b}
   Make
   puts $absent        ;# tclsh exits 1; every build is silent. One definition gives W210.
   ```
   `fn2b_single_def.tcl` is the control.
3. A proc defined in an `if`, followed by a top-level read, is silent even with `if {1}`, on every build. This is `fn4_proc_in_cond_*` and `fn4b_proc_if1_*`. The in-proc read variant (`procif`) is TP.
4. A read inside a `namespace eval`, `namespace eval n {puts $absent}`, is silent on every build, with no proc and no package (`fn3_*`). This accounts for `adv_*ns_proc_call_from_ns` and `adv_*proc_in_ns_called_via_global_fallback`.
5. A TclOO class (`oo::class create`) or a computed-name `apply` at top level, then a read, is silent with and without a package (`pos_top_tcloo_*`, `pos_top_applyname_*`). A literal `apply {{} {proc Make ...}}` is fixed by #3088 (`pos_top_applylit_pkg.tcl`: 0 to 1).

## Summary by label
| Problem | Scope | New or older |
| --- | --- | --- |
| P-A, deep computed or eval setter inside a literal proc, package opaque | in scope | **new** (regression-by-exposure; root cause older) |
| P-B, computed-`proc` definer, in-proc read | adjacent | new in the diff, older root cause |
| P-C, in-proc unseen calls do not taint locals | outside | older |
| P-D, 5 FN groups | outside | older |

## Hand confirmation
`minrepro.py` and `min_results.json` give, for each minimal repro in `fx/min/`: W210 counts for ec039233, `c039519` and `d457b2d0` on tcl8.6 and tcl9.1; ec039233 LSP settled on 8.6 and 9.1; and tclsh 8.6 and 9.1 exit codes and stderr. Every repro agrees across CLI and LSP.

## Files
- `run.py` and `gen.py`: harness and fixture generator. `run.py --recorded` does Part 1.
- `results.json`: ec039233 rows, each with `cli`, `lsp`, `native`, `class` and `cli_lsp_agree`.
- `results-baseline-c3039519.json`: same, CLI only.
- `part1-recorded.json`, `min_results.json`, `minrepro.py`, `fx/` (257 fixtures) and `fx/min/` (minimal repros).
- `run.log` and `run-base.log`: stdout of the two full runs.
