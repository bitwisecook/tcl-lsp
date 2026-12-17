# Independent validation: tcl-lsp PR #3066 (chunk 02: #2959, #2117, #2912, #2913, #2915)

Validator: independent; no product code changed, nothing pushed or commented. Everything is under
`notes/release-2.2.8/validation/chunk-02-2959/` (not committed).

## Verdict: PARTIAL

* Part 1 PASSES. All 100 recorded Tcltest comparisons (20 cases x 5 dialects) reproduce exactly on the fixed binary,
  CLI and settled LSP agree, zero suppressed W210, the per-issue anchors are exactly as the issue comments claim.
* Part 2 FINDS regressions and in-scope defects that the receipts do not cover. The merge turns W210 on for many more
  reads inside tcltest scripts, and a number of those new warnings are false positives on ordinary idioms
  (loop variable in a test name, state shared across tests, `regexp`/`scan` output variables), and one reported-before
  case is now missed. The headline #2117/#2912/#2913/#2915 repros are fixed; the surrounding behaviour is not clean.

Counts (fixed, tcl8.6, 375 target rows; tclsh = ground truth): TP 123, TN 137, FP 54 (+13 stray W210 on lines that
are not a target), FN 55, IND 6. Baseline: TP 64, TN 168, FP 23 (+10 stray), FN 114, IND 6.
Base to fixed, per row: 71 FN to TP, 12 FP to TN, but 43 silent to FP and 12 reported to missed.
Of 617 fixed TP rows (all 5 dialects) the exact `line:col` of the read is right in 612 (CLI); baseline is right in 40 of 320
(it anchors on the `test` word).

## Binaries

| role | path | mtime (UTC) | sha256 (prefix) |
|---|---|---|---|
| fixed CLI | /home/user/rc/target/debug/tcl | 2026-12-17T13:00:15Z | d1b7e4cb4745c255 |
| fixed LSP | /home/user/rc/target/debug/tcl-lsp-server | 2026-12-17T13:00:15Z | 16c3c2e73cb613c5 |
| baseline CLI | /tmp/claude-0/s/252694261972/scratchpad/base-3066p1/target/debug/tcl, built from `e8bf0787^1` = `ec03923371` (#3088 merge) | 2026-12-17T14:21:13Z | 6fdd2339cdef6a3a |
| older baseline CLI | /tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072 (d457b2d0) | 2026-12-16T23:08:43Z | 9c7843e7dfcccc4c |

`git -C /home/user/rc rev-parse HEAD` = `e8bf07872097b0287cb81ed4e9807223494c207f`, tracked tree clean. tclsh: 8.4.20, 8.5.19,
8.6.18, 9.0.5, 9.1.0 (`~/.local/bin/tclshX.Y`). The `/home/user/rc` worktree was not rebuilt or modified.
Note: the older baseline gives results indistinguishable from the first-parent baseline on this suite
(TP 63 vs 64, one row), so only "base" is discussed below.

Conventions: CLI line:col are 1-based; settled LSP line:col are 0-based; columns count characters (the UTF-8 fixture
m21 confirms characters, not bytes). Truth for a target = tclsh output contains `can't read "VAR"` (one fixture class,
`-returnCodes error` masking, uses "no FAILED in output" instead). A warning counts for a target only when it is on the
read's line and names that variable; any other W210 is a "stray" FP. IND = tclsh outcome depends on a run-time
condition (constraint false, iteration-dependent).

## Part 1: replay of the PR receipts (fixed binary)

Fixtures are the archived files listed in `notes/release-2.2.8/tcltest-baseline/product/fixtures.tsv` (all 20 sha256 match).
Each row is the same on tcl8.4, 8.5, 8.6, 9.0 and 9.1 (CLI via `tcl diag --json --show-suppressed`, LSP via the
tcl-probe client with `--settle`; publish was "settled" in all 100). Every CLI string and LSP string equals the recorded
`merged-e8bf0787/product.tsv`; CLI == LSP in 100/100; suppressed W210 rows: 0.

| case | fixed CLI (1-based) | fixed LSP (0-based) | tclsh `can't read` | baseline CLI | 5/5 dialects match receipt |
|---|---|---|---|---|---|
| 2117-imported | none | none | none | none | yes |
| 2117-qualified | none | none | none | none | yes |
| 2117-imported-early | err 8:23 | err 7:22 | err | none | yes |
| 2117-qualified-early | err 8:23 | err 7:22 | err | none | yes |
| 2117-missing | missing 9:53 | missing 8:52 | missing | missing 4:1 | yes |
| 2912-exact | absent 6:13 | absent 5:12 | absent | absent 3:1 | yes |
| 2912-proc | missing 1:20 | missing 0:19 | missing | missing 1:20 | yes |
| 2913-exact | absent 4:30 | absent 3:29 | absent | none | yes |
| 2913-first-removed | absent 3:30 | absent 2:29 | absent | absent 3:1 | yes |
| 2915-exact | absent 2:44 | absent 1:43 | absent | none | yes |
| 2915-imported | absent 3:33 | absent 2:32 | absent | absent 3:1 | yes |
| 2959-order-imported | sameBefore 5:10, skipped 14:10 | 4:9, 13:9 | both | none | yes |
| 2959-order-qualified | sameBefore 4:10, skipped 13:10 | 3:9, 12:9 | both | none | yes |
| 2959-nested-setup-imported | cleanupOnly 15:10 | 14:9 | cleanupOnly | none | yes |
| 2959-nested-setup-qualified | cleanupOnly 14:10 | 13:9 | cleanupOnly | none | yes |
| 2286-t9 / m0 / q0 / v8 | none | none | none | none | yes |
| 2286-m1 | missing 6:44 | missing 5:43 | missing (8.5+) | missing 3:1 | yes |

Notes: the issue comments' anchors (#2912 CLI 6:13 / LSP 5:12; #2913 4:30 / 3:29 and 3:30 / 2:29; #2915 2:44 / 1:43 and
3:33 / 2:32; procedural control 1:20 / 0:19) all reproduce. The baseline column shows the real before-state: #2912/#2915
imported anchored on the `test` word (col 1), #2913 and #2915-qualified silent, 2117 early reads silent.
2286-m1 on tclsh 8.4 does not reach the read (`dict` is absent so `-setup` fails first), while the analyser still warns on
the tcl8.4 profile; not a #3066 matter. The "100 comparisons" are these 20 cases x 5 profiles.

## Part 2: adversarial suite (361 fixtures, 375 targets, 1875 rows per surface)

`gen.py` writes `fx/*.test` + `fx/manifest.json`; `run.py` runs tclsh 8.4-9.1, fixed/base/pre3072 CLI on all five
dialects and the fixed settled LSP on tcl8.6 and tcl9.1 (each fixture alone in its own directory), writes `results.json`;
`summarize.py` writes `summary.md` (all tables). More than the requested 250 fixtures because the first pass exposed
three clusters worth widening (groups e, b, x). Fixture families: both spellings (glob import, single-name import,
relative import, `::tcltest::test`, `tcltest::test`), multiple tests per file, option/positional forms, reads in
setup/body/cleanup, option order, `if`/`foreach`/`for`/`while`/proc/namespace eval/catch/eval/uplevel wrappers,
`customMatch`, `testConstraint`, rename/`interp alias`/wrapper proc/dynamic command, import patterns, user `proc test`
shadows, computed bodies, upvar/global/variable, `-returnCodes error`, eval/uplevel in bodies, eager substitutions,
22 setter commands, later-set and in-catch anchoring.

### Fixed vs baseline (CLI, all fixtures; LSP shown for 8.6 and 9.1)

| surface | dialect | rows | TP | TN | FP | FP stray | FN | IND |
|---|---|---|---|---|---|---|---|---|
| fixed CLI | 8.4 | 375 | 125 | 117 | 72 | 13 | 55 | 6 |
| fixed CLI | 8.5 | 375 | 123 | 131 | 60 | 13 | 55 | 6 |
| fixed CLI | 8.6 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed CLI | 9.0 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed CLI | 9.1 | 375 | 123 | 137 | 54 | 13 | 55 | 6 |
| fixed LSP | 8.6 | 375 | 123 | 136 | 55 | 13 | 55 | 6 |
| fixed LSP | 9.1 | 375 | 123 | 136 | 55 | 13 | 55 | 6 |
| baseline CLI | 8.4 | 375 | 64 | 166 | 23 | 10 | 116 | 6 |
| baseline CLI | 8.5 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| baseline CLI | 8.6 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| baseline CLI | 9.0 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| baseline CLI | 9.1 | 375 | 64 | 168 | 23 | 10 | 114 | 6 |
| older baseline (pre3072) CLI | 8.6 | 375 | 63 | 168 | 23 | 10 | 115 | 6 |

8.4/8.5 differ from 8.6+ because dict, lassign, try and lmap do not exist in those tclsh versions (the read is never
reached, so analyser warnings there score as FP) and `incr` of an unset variable is a read error only on 8.4 (c34). 8.5 to 9.1 are otherwise identical.
In-scope-only (shapes #3066 claims, excludes eval-of-strings, wrapper procs, user procs, computed bodies):
fixed 8.6 TP 122 / TN 137 / FP 54 (+13) / FN 45 / IND 6; baseline TP 62 / TN 168 / FP 23 (+10) / FN 105 / IND 6.
Per group, per spelling, per-dialect and pre3072 tables are in `summary.md`.

Other measurements: CLI vs settled LSP disagree on exactly one fixture (problem 5 below, both dialects); no stray
W210 differences. Correct-anchor accuracy of fixed TP rows: CLI 612 of 617 (the 5 misses are one fixture, a06, x 5
dialects), LSP 244 of 246; baseline 40 of 320. Suppressed W210 rows: 0. Non-W210 collateral: 8 fixtures gain a W220 or
W211 hint that the baseline did not emit (`hints.json`, problem 6).

Score of the claimed fixes inside this suite: the C16 order controls pass (c01-c12, c43-c45 and all setup/body/cleanup
order fixtures c01-c13, c16, c17, c43, c45 are TP/TN in the spellings run, positions exact), second and later `test` commands are checked
(c19 third test, m02 twelfth test: both TP at the exact read), qualified `::tcltest::test` is checked, the read (not the `test` word) is the anchor
(612/617).

## Problems

Severity order. "new" = baseline silent or correct, fixed wrong. "exposed" = baseline did not look at the construct,
the merge now does and gets it wrong or inherits an existing limitation. "older" = same behaviour on baseline.
Each repro is in `fx/min/` (file name given), results for fixed/base/pre3072 CLI, settled LSP and tclsh are in
`fx/min/outputs.txt` and `outputs.json` (script `fx/min/min.py`). All repro outputs below were identical on tcl8.6
and tcl9.1 and CLI == LSP unless stated.

### 1. NEW. False positive: eager substitution of an already-set variable in an imported `test` call
Glob import only (`namespace import ::tcltest::*`); single-name import and qualified spelling are clean. Hits any
`$var` in the test name, description, `-result`, `-constraints` or a double-quoted `-body`, for top-level, loop and
proc-local variables. `foreach i {..} { test t$i ... }` is a very common idiom.

`m27_set_then_eager_name.test`
```
package require tcltest
namespace import ::tcltest::*
set n 5
test t$n {d} -body {}
```
fixed CLI tcl8.6 and tcl9.1: `W210 4:7 Variable 'n' is read before it is set`; fixed LSP 3:6 (same); baseline: none;
tclsh 8.6.18 and 9.1.0: no error. Same family: `m23_foreach_name_eager.test` (fixed 4:11 `i`, base none, tclsh clean),
`m26`, `m28` (`name` 4:12, `val` 4:39), `m29_for_loop_eager.test` (4:11), `m34` (in proc, 5:34), `m35` (desc, 4:9).
Controls that are clean: `m33` (qualified), `m47` (single-name import), `m30` (proc argument), `m24`, `m25`. Suite rows:
about a dozen FP rows at 8.6 (e01-e06, e10-e12, s07, all glob).

### 2. NEW. False positive: variable set by an earlier test is not visible to a later test
Tests run in the caller frame, so state persists across tests; the analyser starts each test from the state before the
first one. All spellings (imported, single import, qualified).

`m01_cross_test_body_set.test`
```
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {set x 1} -result 1
test t2 {d} -body {puts $x}
```
fixed: `W210 4:25 Variable 'x'` (LSP 3:24); baseline none (it never looked at t2); tclsh: clean. Also
`m02_cross_test_setup_set.test` (set in `-setup`, 4:25), `m11_rc_error_set_before.test` (set, then `error`, 4:25),
`m48_cross_test_qualified.test` (3:36), `m10_array_elem_present.test` (`a(k)` 4:25). Suite: c15, c18, c20, c33 (a(k)),
c44, e12. The PR notes list "setup, nested catch, same-command and skipped-branch controls" but none that crosses
two tests.

### 3. NEW. False positive: output variables of `regexp`, `scan`, `binary scan`, `dict for` inside a selected script
Not bound inside -setup/-body/-cleanup; the same commands are understood at top level and for
`set/lappend/append/incr/array set/foreach/catch/lassign/dict set/upvar/regsub/lmap/gets/try/switch -matchvar`.

`m36_regexp_same_body.test`
```
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m; puts $m}
```
fixed `W210 3:41 Variable 'm'` (LSP 2:40); baseline none; tclsh clean. Others: `m03` (setup to body, 3:49),
`m04` (`scan`, 3:46), `m52` (read in cleanup, 3:51), qualified `m51` (`regexp`, 2:52), `m49` (`binary scan`, 2:55),
`m50` (`dict for`, 2:61). Control `m37_regexp_toplevel_before.test`: no diagnostic.

### 4. NEW REGRESSION (reported before, missed now) and still-wrong qualified: a later top-level `set` hides an earlier read
`m05_set_after_test.test`
```
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {puts $x}
set x 1
```
tclsh 8.6.18 and 9.1.0: `can't read "x"` (test FAILED). fixed (CLI, LSP, both dialects): only `W220 4:5 Assignment to 'x'
is never read`, no W210. Baseline: `W210 3:1` (anchored on `test`, but reported). Plain control `m54_plain_control_set_after.tcl`
(`puts $x` then `set x 1`): `W210 1:6` on every binary. Same with single import (`m46`) and inside `if {1}` (`m53`);
suite x01, x03, x04, x07, c14, rows 12 at 8.6. The qualified spelling (`m45`) is silent on baseline and fixed, so #2915's
qualified path is also missed here. Proc-local reads with a later global set are fine (x02, x08).

### 5. NEW. Imported `test` in a proc after a local `set`: CLI and LSP disagree, both wrong
`m55_proc_local_set_then_test.test`
```
package require tcltest
namespace import ::tcltest::*
proc s10p {} {
    set s10v 1
    test t1 {d} -body {puts $s10v}
}
s10p
```
tclsh: clean. fixed CLI (8.6 and 9.1): `W220 4:9 Assignment to 's10v' is never read` (no W210); fixed LSP (settled, 3
runs): `W210 4:28 Variable 's10v' is read before it is set`; baseline none. Qualified spelling is clean.

### 6. NEW (imported), older (qualified). Hint noise: set at top level then read in a body is reported as never read
`m56_toplevel_set_then_body_read_w220.test` (`set x 1` then imported `test ... -body {puts $x}`): fixed `W220 3:5 Assignment
to 'x' is never read`, baseline none, tclsh clean. The qualified control `m57` has the same W220 on baseline and fixed
(older). Eight fixtures gain W220 or W211 (`hints.json`: c13 glob and one, c35, c37, s04, s05, s10, s21).

### 7. OLDER (unchanged) false positive: a user-defined or non-tcltest `test` is treated as tcltest
`m06_user_proc_test_no_tcltest.tcl`: `proc test {args} {puts hi}` then `test t1 {d} -body {puts $x}`: fixed, baseline and
pre3072 all `W210 2:1 Variable 'x'` (anchored on the `test` word, LSP 1:0); tclsh clean (the body is never run). Same for a
user proc overriding the import (`m12`, 4:1), a namespace-local proc (`m21`, 5:9), an unimported unqualified `test`
(`m09`, 2:1; tclsh: invalid command name "test"), `namespace forget` and other-name imports (a10, a11). The PR text says the document command surface is consulted first; this does not happen
for these shapes. Exposed by #2913 (all tests now checked): `m22_proc_defined_after.test` warns `b` at 5:1 (call
after `proc test`), baseline reported only the first test. New and low severity: `m08_qualified_no_package_require.test`
warns `W210 1:36` for `::tcltest::test` with no `package require` (tclsh: invalid command name; baseline silent).

### 8. EXPOSED/OLDER anchor: a read inside `catch` is reported at the `catch` word
`m14_in_catch.test` (`catch {` on line 3, `test t1 ... {puts $x}` on line 4): fixed `W210 3:1`, baseline none, tclsh
`can't read "x"`. Suite x05 (5 spellings) and x06: the target row is FN with a stray FP at the catch. This is the generic
`catch` anchoring (control `m58_plain_catch_anchor_control.tcl`: `W210 1:1` on baseline and fixed), not tcltest
specific, but it means the read is not anchored in tcltest-in-catch.

### 9. OLDER misses (unchanged on baseline; most are out of the PR's claimed scope)
tcltest inside `namespace eval` (`m13`), `uplevel #0` (`m17`), `namespace import` inside a namespace (`m18`), `$::x`
(`m19`), a double-quoted body with `\$x` (`m15`), `variable x` followed by a read (`m16`), `upvar #0` to an unset
global (c38), body from a variable or `[concat ...]` (`m10`), eval of a string, a user proc forwarding to tcltest, and
a missing array element (`a(z)` after `array set a {k 1}`, the PR's stated precision limit; baseline reported it only
at the `test` word, fixed misses it, `m10`). `-constraints` with a satisfied constraint is missed for the glob
spelling (c46) but caught for the qualified one. IND rows: constraint-false and constraint-dynamic are silent for the
glob spelling and warn for the qualified one; the iteration-dependent `s08` warns in both.

### Not found
No diagnostic differs between tcl8.5, 8.6, 9.0 and 9.1 (and 8.4 only where tclsh differs). No suppressed W210. LSP
settled in every probe. UTF-8 and CRLF fixtures anchor correctly (m21, m22 are TP with exact column).

## Files
`REPORT.md`, `gen.py` (fixtures), `run.py` (Part 1 + Part 2; `--only=prefix,...` re-runs and merges a subset),
`summarize.py` (to `summary.md`), `hints.py` (to `hints.json`), `results.json` (all rows, positions, binary shas),
`fx/*.test` + `fx/manifest.json` (361 fixtures), `fx/min/` (repros m01-m58, `min.py`, `outputs.txt`, `outputs.json`),
`run.log`, `run2.log`, `hints.log`. Not committed.
