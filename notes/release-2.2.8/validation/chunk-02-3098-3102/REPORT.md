# Validation of chunk 02: W210 fixes #3112 (#3098) and #3113 (#3102-#3105)

Validator: independent, read-only on product code. Nothing committed, pushed, filed or commented.
All CLI positions are **1-based** `line:col`; all LSP positions are **0-based** `line:col` unless stated otherwise.
Every row compares the analyser with the pinned tclsh of the same dialect (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0).

## Verdicts

| PR | issue | verdict | one line |
|---|---|---|---|
| #3112 (`899dcbed`) | #3098 / C279 | **PARTIAL** | The exact claimed shapes are fixed on CLI and LSP in all 5 dialects, receipts replay 70/70. 557 false-positive rows disappear, no new false positive appears. But (a) 120 real reads that warned before are now silent (computed-head setters that only touch their own frame), and (b) the same setters still produce the false W210 when the call sits inside `catch`/`if`/`foreach`/`switch`. |
| #3113 (`504254ba`) | #3102-#3105 / C281-C284 | **PARTIAL** | #3104 and #3105 PASS. #3103 PASS on the CLI for same-block shapes, but the LSP still warns on proc-wrapped cross-test reads (CLI/LSP now disagree). #3102 is fixed only for the first `test` of a block: eager words of the 2nd and later tests still warn. 900 + 180 rows improve, 40 rows regress (30 lost TP, 10 new FP). |

Per issue: #3098 PARTIAL, #3102 PARTIAL (first test only), #3103 PARTIAL (CLI yes, LSP in procs no), #3104 PASS (one lost-TP side effect, N-2), #3105 PASS.

The claims in the PR/issue comments themselves are **reproduced**: every number in Part 1 matches. The problems below are in shapes next to the claimed ones.

## Binaries

| label | what | `--version` | CLI mtime (UTC) | LSP mtime (UTC) | sha256 (first 16) CLI / LSP |
|---|---|---|---|---|---|
| fixed | `/home/user/rc/target/debug/{tcl,tcl-lsp-server}` (not touched) | `tcl 2.2.7-687+g504254ba` | 2026-12-17 21:19:23 | 2026-12-17 21:19:23 | `9815d181793e3223` / `e385598f48baafcb` |
| b1 | `899dcbed` = merge of #3112, the first parent of `504254ba`; isolates #3113 | `tcl 2.2.7-670+g899dcbed` | 2026-12-17 21:24:02 | 2026-12-17 21:24:02 | `3c6ed0155c41e6c5` / `bbb0c85557e1dc0a` |
| b0 | `67b9a2b7` = first parent of `899dcbed` (`rust` just before #3112); isolates #3112 | `tcl 2.2.7-660+g67b9a2b7` | 2026-12-17 21:51:31 | 2026-12-17 21:51:31 | `6a8fe6b1d7a3305b` / `42b60c5e31325dc2` |

Build: `git worktree add` under `/tmp/claude-0/s/252694261972/scratchpad/v3112/{b0,b1}`, `source scripts/dev/agent-build-env.sh`, own `CARGO_TARGET_DIR`, `.deps` copied from `/home/user/rc/rust/.deps`, `cargo build -q -p tcl-cli -p tcl-lsp-server`. (I first built b0 at `b5ddb6a1`, the PR-branch tip, by mistake; every result from that binary was discarded and b0 was rebuilt at `67b9a2b7`. The first-parent check: `git rev-parse 899dcbed^1` = `67b9a2b7`, and `504254ba^1` = `899dcbed`.) The build trees were deleted afterwards to free disk; only the binaries remain in that scratch dir.

Pinned shells: `~/.local/bin/tclsh8.4` (8.4.20), `tclsh8.5` (8.5.19), `tclsh8.6` (8.6.18), `tclsh9.0` (9.0.5), `tclsh9.1` (9.1.0).

## Part 1: replay of the recorded receipts (fixed binary)

The receipts do not store fixture sources, and their replay scripts hard-code `/tmp/tcl02-*` and `target/debug`. I rebuilt the fixture sets from the tracker (paths in `scripts/` header comments and below), then ran a path-parameterised copy of the receipt's own `replay-product.py` (`scripts/replay_product.py`: same `tcl_probe.py diag --json --require-fresh --show-suppressed` and `lsp diagnostics --settle --require-fresh` calls, same row format). The product TSVs were then diffed against the receipts' TSVs. Native outcomes were re-run by `scripts/native_replay.py` (exit code plus stdout, temp paths and timings normalised, package-index stderr noise ignored) and compared with the receipts' `native.json`.

| set | source of fixtures | rows | CLI + settled LSP vs receipt TSV | native vs receipt `native.json` |
|---|---|---|---|---|
| #3098 exact C279 | `validation/chunk-01-2914/fx/min/{fp4_renamedproc_pkg_tcl_opaque,fp5_*,fp6_*}.tcl` | 25 (5 x 5) | **25/25** identical (all zero W210, CLI = LSP) | in the 70 below |
| #3098 archived #3088 | `notes/2914/repros/*.tcl`, `notes/2914/repros/chunk-01/*.tcl` | 45 (9 x 5) | **45/45** identical | in the 70 below |
| #3098 native | both sets | 70 | n/a | **70/70** |
| #3102-5 archived #3066 | `notes/2117/fresh-check`, `notes/2286/group6`, `notes/release-2.2.8/tcltest-baseline/{repros,native}`, `notes/2117/ordered-body` | 100 (20 x 5) | **100/100** (the script's own 100/100 self-check) | **100/100** |
| tcltest reported + supplemental | `validation/chunk-02-2959/fx/min/m*` | 135 (27 x 5) | **135/135** | **135/135** |
| array invalidation | `notes/3103/chunk02-array-review/*.test` | 10 (2 x 5) | **10/10** | **10/10** |
| scalar output | `notes/3104/chunk02-scalar-review/fixtures` | 60 (12 x 5) | **60/60** | **60/60** |
| **#3102-5 total** | | **305** | **305/305** | **305/305** |

No `CLI/LSP mismatch` line was printed by any replay. The reconstructed fixtures reproduce the receipts' W210 positions exactly, which also validates the reconstruction. The `--require-fresh` gate was checked against the `/home/user/tcl-lsp` source tree (HEAD `7bd3ca6637`), not the `rc` tree the binary was built from, so "fresh" there only means "not older than the newest source file there". Files: `results/part1/`, `part1-native-replay.json`.

## Part 2: adversarial fixtures

Fixtures: `fixtures/` (1982 files, `manifest.json` gives the group). Generators: `scripts/gen.py` (1889) and `scripts/gen2.py` (93, added after finding E-1). Runners: `scripts/run_cli.py`, `run_native.py`, `run_lsp.py`, `score.py`. Raw results: `results/part2/`, scoring `results/score/`.

| group | fixtures | shapes |
|---|---|---|
| `3098` | 1296 | 25 setter kinds x up to 21 call arrangements x headers (`none`, `package require tcltest`, `+ namespace import ::tcltest::*`, msgcat, failed package load) + 38 hand shapes. Setters: `eval` (literal, string, list, computed), `uplevel` (1, #0, list, computed head), `upvar` (1, #0, by name, array), `{*}`, `$cmd` computed names, `interp alias` (to proc, to `set`), `namespace eval`, `apply` (+ `uplevel 2`), `trace`, `global`, local-only, no-op, computed `proc` definer (`rename proc`). Arrangements: top level, `if` true/never/else, `catch`, `foreach`, `while 0`, `switch`, never called, read before the call, inside a proc, proc-then-top read, defined after use, redefined (no-op / setter), renamed, deleted, `namespace eval` call, called twice, read in another proc, read in a list, array-element read. |
| `tcltest` | 593 | 197 templates x {`test` imported by glob, `::tcltest::test` qualified, single-name import} (+ 23 header/user-defined-`test` forms): `-setup/-body/-cleanup`, positional 4/5-arg forms, `-constraints` (false, true, dynamic, list), `-match glob/regexp/custom`, `customMatch`, `testConstraint`, `makeFile/viewFile/removeFile`, nested in `foreach/for/while/proc/if/catch/namespace eval`, eager name/description/result/constraint/option words, cross-test sets (scalar, array element, sibling, whole-array unset, `array set`, dict, `dict for/with/update`, `lassign`, `regexp`/`scan`/`binary scan` outputs incl. unmatched/partial/element/inline/indices), `upvar`/`global`/`variable`/`uplevel`/`eval` in bodies, user-defined `test` proc (#3106), early reads with later top-level writes (`set`, `lappend`, `append`, `array set`, element, `regexp`), real read-before-set controls. |
| `tcltest2` | 93 | 31 templates x 3 header forms: two or more `test` commands in one block, eager words (name, description, result, constraints, dq body) reading a variable set before the first test. |

Scoring (`scripts/score.py`), per fixture x dialect x binary: the analyser "warns" if it emits an active W210 (suppressed ones are recorded but not counted; there were none in the fixtures). tclsh "absent" = the run printed `can't read "v": no such variable | no such element in array | variable is array | variable isn't array` (tcltest reports failed tests on stdout, so this also catches reads inside test scripts). TP = warns and tclsh hit an absent read on the same variable; TN = neither; FP = warns, tclsh clean; FN = silent, tclsh hit an absent read; IND = tclsh died for another reason (mostly commands missing in 8.4: `dict`, `apply`, `{*}`, `lassign`). Position check: every TP position starts at `$var` (0 off in all rows).
Limit of the oracle: tclsh "clean" does not mean the warning is wrong. A read guarded by `catch`/`info exists`, or in a test that tclsh skips through a constraint, is tclsh-clean yet a legitimate W210. Those rows are scored FP and are the same on all three binaries, so they do not affect the baseline comparison.

### Totals by binary (all five dialects, 9910 fixture-dialect rows per binary)

| group | binary | TP | TN | FP | FN | IND |
|---|---|---|---|---|---|---|
| 3098 (6480 rows) | b0 | 1891 | 2107 | 1240 | 1135 | 107 |
| | b1 | 1771 | 2664 | 683 | 1255 | 107 |
| | fixed | 1771 | 2664 | 683 | 1255 | 107 |
| tcltest (2965 rows) | b0 | 756 | 746 | 1136 | 279 | 48 |
| | b1 | 756 | 746 | 1136 | 279 | 48 |
| | fixed | 906 | 1636 | 246 | 129 | 48 |
| tcltest2 (465 rows) | b0 | 45 | 130 | 290 | 0 | 0 |
| | b1 | 45 | 130 | 290 | 0 | 0 |
| | fixed | 45 | 150 | 270 | 0 | 0 |
| **all** | b0 | 2692 | 2983 | 2666 | 1414 | 155 |
| | b1 | 2572 | 3540 | 2109 | 1534 | 155 |
| | fixed | 2722 | 4450 | 1199 | 1384 | 155 |

Per-dialect tables: `results/score/totals.md` (4 dialects x 3 binaries x 3 groups; the tcl8.4 column has more IND because 8.4 lacks `dict`/`apply`/`{*}`).

Reading: #3112 does not touch the tcltest group (b0 = b1 row for row) and #3113 does not touch the 3098 group (b1 = fixed row for row). That isolation is clean.

### Classification changes between binaries

`results/score/changed-classification.tsv` lists every fixture x dialect whose class differs between b0, b1 and fixed: 1817 rows, 370 fixtures (full list there). Transitions:

| step | transitions (rows; each fixture appears 5x, once per dialect) |
|---|---|
| b0 -> b1 (#3112) | FP -> TN 557, **TP -> FN 120**; nothing else |
| b1 -> fixed (#3113) | FP -> TN 900 (tcltest) + 20 (tcltest2); FN -> TP 180; **TP -> FN 30**; **TN -> FP 10**; nothing else |

`results/score/new-regressions.tsv` has the 160 regression rows (fixture, dialect, tclsh verdict, class and positions on each binary).

### LSP vs CLI

Settled LSP W210 (via the `tcl-probe` driver, `--settle`, isolated server dir per file) compared with the CLI:
* 140 fixtures (every regression, 60 random #3098 changes, 60 random #3113 changes) x 3 servers, tcl8.6: 417/420 agree. The 3 disagreements are `tt_proc_cross_test__imp` on fixed (E-4) and `tt_proc_set_after_test__imp` on b0 and b1 (CLI silent, LSP warns; both agree again on fixed).
* 375 more fixtures on the fixed server (`__imp` tcltest, user-defined `test`, and the 7 core #3098 arrangements): 374 agree, 1 disagreement (E-4).
* 59 proc-containing tcltest fixtures x tcl8.4 and tcl9.1 on the fixed server: 114/118 agree, the 4 disagreements are E-4 again (`imp` and `one` forms).
* 11 hand variants (`results/part2/lsp-proc-variants/v1-v11.tcl`: proc, `namespace eval`, `if`, `foreach`, `apply` wrappers; setup-to-body, 3-test chain, `regexp` output, `puts` between tests) on the fixed server: LSP warns for every proc-wrapped cross-test variant (v1, v2, v3, v7, v8) and is silent for the others; the CLI is silent for all 11. Confirms E-4.

## Problems

Minimal repros are in `minrepro/` (one file each); the full per-dialect table with CLI, tclsh for every dialect is `minrepro-cli-tclsh.md`; the one-line summary with LSP 0-based positions is `minrepro-table.md`. Positions below are tcl8.6; all other dialects are identical unless said. Severity is my judgement.

### New with #3112 / #3113 (correct on the relevant baseline, wrong on fixed)

**N-1 (#3112, low-medium): real reads after a computed-head setter no longer warn.** 120 rows (24 fixtures x 5 dialects: `cmdsetloc`, `uplvlcomp`, `eval_arg_local`, `interp_eval_slave`). `N1_3112_cmdsetloc_top`:
```tcl
proc Make {} {set c set; $c absent 1}
Make
puts $absent
```
tclsh 8.4-9.1: `can't read "absent": no such variable`, rc 1. b0 CLI `3:6` / LSP `2:5` warns (TP); b1 and fixed silent on CLI and LSP. The setter writes only `Make`'s own frame, so the global read really fails. Variants: `N1p` (same with `package require tcltest`), `N2_3112_evalargs_local` (`proc Run {args} {eval $args}; Run set absent 1; puts $absent`), `N3_3112_uplevel_computed_frame` (`$::c 1 {set absent 1}` in `Make`, called from `run`, read at top level, i.e. a *different frame*; b0 `5:6` warns, fixed silent). This is the conservative price of the fix and may be accepted, but the PR text says reads "in a different frame" stay visible; that holds for literal `uplevel 1` setters (preserved, `uplvlit__procthentop` TP on all binaries) and not for computed-head ones.

**N-2 (#3113, low): element-output of `regexp` then another element or the whole array no longer warns inside a test script.** 30 rows (`tt_regexp_array_out_other`, `tt_regexp_array_out_whole`, 3 header forms x 5). `N4_3113_regexp_elem_other`:
```tcl
package require tcltest
namespace import ::tcltest::*
test t1 {d} -body {regexp {a} a m(1); puts $m(2)}
```
tclsh: test fails with `can't read "m(2)": no such element in array` (whole-array variant: `can't read "m": variable is array`). b0/b1 CLI `3:44` (`m(2)`; `m` for the whole variant), LSP `2:43`; fixed silent on both. Context: `set m(1) 1; puts $m(2)` inside a test body is silent on all three binaries (older gap, element reads in test scripts), while the same at top level warns, so b1's warning here was incidental; still, it is a lost true positive.

**N-3 (#3113, low): a body guarded by a computed constraint now warns.** 10 rows (qualified and single-import forms; the glob-import form is silent because of E-5). `N5_3113_computed_constraint`:
```tcl
package require tcltest
::tcltest::testConstraint hasx [info exists x]
::tcltest::test t1 {d} -constraints hasx -body {puts $x}
```
tclsh: constraint false, test skipped, rc 0, no error. b0/b1 silent; fixed CLI `3:54`, LSP `2:53`. Arguably reasonable (the analyser cannot evaluate the constraint), but it is new and a plausible idiom. Related by design: any `-constraints` test is treated as possibly skipped even after `testConstraint yes 1` (`tt_constr_true_prior`, qualified/single forms: FP on b1 and fixed alike).

### Exposed (in the claimed area, unchanged between baselines and fixed)

**E-1 (#3102, high): bound eager words are only cleared for the first `test` of a block.** Every second and later `test` in the same block still gets W210 on its name/description/`-result`/`-constraints`/double-quoted body when it reads a variable that was set before the first test. 270 `tcltest2` rows are FP on fixed (45 TP / 150 TN / 270 FP overall; 20 improved). The warning also *moves* rather than disappears: for a two-test loop b0/b1 flag the first test, fixed flags the second.
`M1_3102_second_test_eager_name`:
```tcl
package require tcltest
namespace import ::tcltest::*
set i 1
test t1 {d} -body {}
test u$i {d} -body {}
```
tclsh 8.4-9.1: clean, rc 0. b0 = b1 = fixed CLI `5:7` (`$i`), LSP `4:6`. `M2_3102_foreach_two_tests` (`foreach i {1 2} {test a-$i ...; test b-$i ...}`): b0/b1 CLI `4:12` LSP `3:11`; fixed CLI `5:12` LSP `4:11` (first test cleared, second flagged). `M3` (`"d $i"` description), `M5` (qualified `::tcltest::test`) the same. A `set` between the two tests clears it (`m_set_between`). Both repros in the issue use one test per block, which is why the receipts do not see this. Probably the commonest tcltest shape in real files.

**E-2 (#3098, medium): the fixed setters still warn when the call is nested.** Computed-head, `eval`-string, `eval` computed, `{*}`, `namespace eval` and `uplevel`-computed setters, called inside `catch`, `if {1}`, `if/else`, `foreach` or `switch` and read after, are FP on b0, b1 and fixed alike (tcl8.6, header none: 5 of the 21 arrangements per setter; with package/glob import: `catch`/`foreach`/`iftrue`). Even the literal `uplevel 1` setter is FP inside `catch`. `X1b_if_computed_setter`:
```tcl
package require tcltest
proc Make {} {eval "set ::absent 1"}
if {1} {Make}
puts $absent
```
tclsh: rc 0. CLI `4:6`, LSP `3:5`, all three binaries. `X1_catch_setter` (`proc Make {} {uplevel 1 {set absent 1}}; catch {Make}; puts $absent`): CLI `3:6`, LSP `2:5`. `X1c_foreach_computed_head` is the issue's own `$::c #0 {...}` shape inside `foreach`. This looks like the same mechanism as the known cross-block #3118 (a write in a nested block is not carried to the code after it), so I name it but report it separately because #3118 is stated for tcltest only.

**E-3 (#3098, low): an `apply` setter still produces the false W210 at top level.** `X2_apply_setter`: `proc Make {} {apply {{} {set ::absent 1}}}; Make; puts $absent` warns CLI `3:6` / LSP `2:5` on b0, b1, fixed; tclsh 8.5-9.1 clean (8.4: no `apply`). In the matrix `apply` is FP in 8-11 and `applyup` in 7-10 of the 21 arrangements per header (tcl8.6).

**E-4 (#3103, medium): the LSP does not get the #3113 fix for proc-wrapped tests; CLI and LSP now disagree.** `M4_3103_lsp_proc_cross_test`:
```tcl
package require tcltest
namespace import ::tcltest::*
proc run {} {
    test t1 {d} -body {set x 1}
    test t2 {d} -body {puts $x}
}
run
```
tclsh: clean. CLI b0/b1 `5:29` warns, fixed silent. LSP (settled) b0, b1 and fixed all `4:28` (0-based). Reproduced on tcl8.4, 8.6 and 9.1. Same for `-setup`-to-body, three-test chains, `regexp` output, an intervening `puts`, and a prior `set y 0` inside the proc; qualified `::tcltest::test` agrees (silent), `namespace eval`, `if`, `foreach`, `apply` bodies are fine. 375+140+118 LSP comparisons found no other divergence. The receipts' 305 pairs contain no proc-wrapped cross-test, so "CLI and settled LSP agree" holds only for the receipt set.

**E-5 (#3103 / constraints, medium): after any glob-imported tcltest command other than `test`, later W210s inside tests are silent.** `X4_globimport_testConstraint`:
```tcl
package require tcltest
namespace import ::tcltest::*
testConstraint no 0
test t2 {d} -body {puts $x}
```
tclsh: test fails `can't read "x": no such variable`. CLI/LSP silent on all binaries. Same after `cleanupTests`, `viewFile`, `makeFile`, `customMatch` (`X4b`, `tt_match_custom_read`, `tt_makefile_read_unset`). With `::tcltest::testConstraint` the warning appears. Consequence for the #3113 claim "constraints that skip a prior test": `X4c` (`testConstraint no 0; test t1 -constraints no -body {set x 1}; test t2 -body {puts $x}`) is correct (TP) only for the qualified/single-import forms and silent (FN) for the usual glob import. Looks like the #3088 opaque-module rule applied to an unresolved imported command.

**E-6 (#3103, low-medium): `[makeFile ...]` assigned in `-setup` and read in `-cleanup` warns.** `X5_makefile_setup_cleanup`: `test t1 {d} -setup {set f [makeFile hello f.txt]} -body {} -cleanup {puts $f}` with the glob import: CLI `3:75`, LSP `2:74`, all binaries; tclsh clean. With `set f 1` or `[string length a]` it is clean; with `::tcltest::makeFile` too.

**E-7 (#3103 arrays, low): a computed array index in a later test warns.** `X6_array_dynamic_index`: `test t1 -body {set a(1) 1}` then `test t2 -body {set k 1; puts $a($k)}`: CLI `4:34`, LSP `3:33` (`a`), tclsh clean. At top level the same is silent.

**E-8 (tcltest, low): a variable named like the test name or description is never warned.** `X7_name_collision`: `test t2 {d} -body {puts $t2}`; `X7b`: `test t2 {d} -body {puts $d}`. tclsh: `can't read "t2"` / `"d"`; all binaries silent (with another name the same line warns). Looks like the name/description words are being bound as variables. My fixtures use the description `d` and so hide any read of `$d` (e.g. `tt_dict_set_unset_read`).

**E-9 (#3103 cross-block, low; resembles #3118): `catch {test t1 ... -body {set x 1}}` then a later test reading `$x` warns.** `X8_catch_cross_test`: CLI `4:25`, LSP `3:24`, tclsh clean, all binaries. Same family: `tt_catch_cross`.

**E-10 (#3098 coverage, low): setter summaries are stale or order-blind.** (a) Redefinition: `proc Make {} {uplevel 1 {set absent 1}}; proc Make {} {}; Make; puts $absent` (`X3_redefined_setter`): tclsh errors, all silent (24 of 25 setters, every header). (b) A read before the call: `proc Make {} {global absent; set absent 1}; puts $absent; Make` (`O1_readfirst_global_setter`): tclsh errors, all silent; the `global`, literal-`eval`, `alias`, `trace` setters are silent for a read before or without any call. Both are identical on b0, b1, fixed and also at top level without a package (generic), so they are older behaviour in the area the task asked me to probe.

### Older (generic, same on all binaries, outside the fixes)

* **O-2 `upvar` alias write then read of the target:** `upvar #0 g y; set y 1; puts $g` warns at top level (CLI `3:6`, LSP `2:5`, tclsh clean) and inside tests (`tt_upvar_set_through*`, 4 shapes).
* **O-3 same-block only:** `test t1 -body {set x 1}; if {...} {puts hi}; test t2 -body {puts $x}` still warns (CLI `5:25`): this is the known #3118.
* **O-4 user-defined `test` proc:** `proc test {n d args} {}` with later reads warns/doesn't per #3106 (`O4_user_defined_test_proc`, CLI `3:1`, LSP `2:0`; the 6 `tt_ud_*` rows); known, not re-reported.
* By-design warnings scored FP by the oracle: reads inside `catch {...}` / guarded by tclsh-skipped constraints.

None of #3083, #3084, #3099, #3118 (named above), #3106 (named above), #3121-#3126, #2290 was otherwise needed.

## Corpus differential

Corpora (paths only, nothing copied): `/home/user/tcl-lsp/tmp/tcllib-2.0/**/*.test` (420 files, dialect tcl8.6), `/home/user/tcl-lsp/tmp/tcl9.1.0/tests/*.test` (176 files, tcl9.1), `/home/user/tcl-lsp/tmp/tcl8.6.18/tests/*.test` (152 files, tcl8.6). Files over 400 KB or that took over 300 s in the debug build were skipped (fixed: 72 skipped, 674 analysed; b1: 88 skipped, 658 analysed; the same big files such as `socket.test`-class suites dominate). `scripts/run_corpus.py`, `scripts/corpus_diff.py`; rows matched on (file, line, col, variable).

| comparison | files compared | active W210 rows before | after | NEW | LOST |
|---|---|---|---|---|---|
| b1 (`899dcbed`) -> fixed (`504254ba`), i.e. #3113 | 658 | 95 | 95 | **0** | **0** |
| b0 (`67b9a2b7`) -> b1, i.e. #3112, on a subset (all 68 files with any W210 plus 60 random others, 126 completed; 2 timed out on both) | 126 | 93 | 93 | **0** | **0** |

The full b0 run over all 748 files did not finish (the debug build needs over an hour per binary and the session was interrupted twice); #3112 is therefore only compared on the subset that contains every W210-bearing file, which is where a change could show. Fixed produces 105 active W210 rows over 674 files: 41 tcllib, 32 Tcl 9.1 tests, 32 Tcl 8.6 tests. Zero suppressed W210.

Hand check of a sample (every 9th row, 12 rows): all are unchanged from before the fixes and none is in a shape these PRs touch. Examples: `tcl8.6.18/tests/append.test` 187:1 `x` (a `-setup`/`-body` test whose script reads `x` after `trace`/`unset` games; reported at the `test` word), `tcl8.6.18/tests/lmap.test` 126:1 `b` and `tcl9.1.0/tests/lmap.test` 175:1 `i` (positional test form, variables set by `lmap` inside a `namespace eval` in the script), `tcl8.6.18/tests/unixFile.test` 61:1 `oldPath` (set inside an earlier `catch {...}`), `tcl9.1.0/tests/utfext.test` 161:39 `srcPrefixChar` (set in a `switch` arm), `tcl9.1.0/tests/winFile.test` 129:28 `type` (read through `[set $type]`, loop variable of `foreach type`), tcllib `grammar_fa/tests/fa_*.test` 10:12-10:23 `setimpl` and `struct/graph/tests/command.test` 14:20 `impl` (test names `${setimpl}` where the variable is defined by a sourced support file). I judged these by reading the surrounding source only (not by running each test file under tclsh), as probable false positives from cross-block sets, sourced files and computed names, outside #3098-#3105 and identical on every binary, so the corpus shows **no regression and no improvement** from either PR: the corpora contain no instance of the shapes fixed (an eager word read after a set in the same block, with an imported `test`) because the real suites mostly use `test` without `namespace import`-visible bindings, or define variables in `source`d helpers. I also reduced the winFile and socket shapes by hand and could not reproduce them standalone; they depend on context in the original files.


## Files

* `REPORT.md` (this), `minrepro-cli-tclsh.md`, `minrepro-table.md`, `minrepro/*.tcl`
* `fixtures/` (1982 `.tcl` + `manifest.json`); `scripts/`: `gen.py`, `gen2.py`, `run_cli.py`, `run_native.py`, `run_lsp.py`, `score.py`, `run_minrepro.py`, `mr_table.py`, `replay_product.py`, `native_replay.py`, `run_corpus.py`, `corpus_diff.py`
* `results/part1/` (receipt replays: product TSV + CLI JSON per set, plus LSP JSON), `part1-native-replay.json`
* `results/part2/` (CLI JSON for b0/b1/fixed, tclsh `native.json`, LSP JSON, corpus JSON)
* `results/score/`: `totals.md`, `all-scores.tsv` (every fixture x dialect x binary with positions), `changed-classification.tsv`, `new-regressions.tsv`, `wrong-on-fixed.tsv`, corpus diffs
