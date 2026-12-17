# Validation of chunk 02 / PR #3075 (issue #2960, C10)

Verdict: **PARTIAL**. The advertised a0/a3 counts reproduce exactly. The fix tracks a literal name list handed to a
name-list formal, but only for helpers that assign a formal (`set v $x`). The duplicate-formal "controls" are
contaminated by an unrelated false positive. Several adjacent shapes stay silent or over-warn.

## Setup
- rc HEAD `d8f42ef360ebf7ad21a0b610b485fb35a543c12b` (detached). `tcl` mtime 2026-12-17T00:08:11Z, sha256 `ca0d58ca...`;
  `tcl-lsp-server` mtime 00:08:11Z, sha256 `f91729dd...`. These differ from the chunk's recorded hashes (built at another path).
  `--require-fresh` was not used (it checks the tcl-lsp checkout, not rc); I relied on HEAD plus the mtime.
- tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0. CLI: `tcl diag --show-suppressed` per profile 8.4-9.1. LSP: settled, 8.4 and 9.1.
- Positions: CLI is 1-based line:col, LSP 0-based. `run.py` regenerates `fx/` and `results.json`. Each CLI/LSP run sees one fixture alone.

## 1. Chunk comparisons rerun
| claim | result |
|---|---|
| a0 clear, a3 W210 on 5 profiles, CLI == LSP (10 pairs) | confirmed. a3 W210 `msg` at CLI 18:12, LSP 17:11 (0-based), all 5 profiles. a0 clear. Suppressed W210 rows: 0. |
| 10 duplicate-formal pairs CLI == LSP | confirmed: CLI 6:5, LSP 5:4 on both files, all profiles. **But see problem P1.** |
| legacy-a0 clear, legacy-a3 12:12 on 5 CLI profiles | confirmed |
| native 8.4-9.1 | a0 exit 0, a3 exit 1 (`can't read "msg"`), bound-first 0, missing-second 1, legacy-a0 0, legacy-a3 1; same on all 5 shells |

## 2. Own fixtures (`fx/`, 75 files, 49 f-series, 22 x-series with `set v $x`, g01-g07)
Ground truth = tclsh run (read errors with `can't read` vs. runs OK). 4 lmap fixtures give n/a on 8.4/8.5 (no `lmap`). 4 are path-dependent ("ambiguous") and are not counted.

| surface | TP | FN | TN | FP | n/a |
|---|---|---|---|---|---|
| CLI 8.4 | 10 | 22 | 32 | 3 | 4 |
| CLI 9.1 | 10 | 23 | 35 | 3 | 0 |
| LSP 8.4 | 10 | 22 | 32 | 3 | 4 |
| LSP 9.1 | 10 | 23 | 35 | 3 | 0 |

CLI 8.5/8.6/9.0 match 8.4/9.1 (aside from lmap n/a). **CLI and LSP never disagree** (0 of 75 fixtures; the same 0 in part 1).
Where the PR's shape applies (`proc h {l x} {foreach n $l {upvar 1 $n v; set v $x}}` called with a literal list), results are right:
listed names stay silent, unlisted names, an empty list, upvar-0, two-level calls, if-not-taken and defined-after all warn (x28, x37, x35, x26, x33).
Silent when it should be: variable list, `[list a b]`, bare word, `{a b}` with a space, `$::gx`, `a(x)`, `info exists`.

## 3. Mismatches (all profiles unless noted)
| id | minimal repro (proc p ends with the read) | tclsh | analyser | in fix scope? |
|---|---|---|---|---|
| P1 | no helper: `proc p {} {puts [list [info exists zz]]}` (g04). Dup-formal: `init {first} {second} 1; puts [list [info exists first] [info exists second]]; return $first` (g05; = chunk `bound-first.tcl`) | runs (`1 0`) | **W210 `zz`/`second` at the `puts` line** (FP) | Pre-existing, outside #2960. But it makes both chunk duplicate-formal controls non-discriminating: bound-first warns although Tcl is fine, and missing-second reports 6:5 (the `puts`) not the real read at 7:12. The same shape without `info exists` is correct (g06 TP at 4:12, g07 TN). The chunk's "first bound, second warns" is not demonstrated by those two files. |
| P2 | `proc h {l} {foreach n $l {upvar 1 $n v; set v 1}}` ... `h {a b}; puts $c` (f28; also f37 `h {}`, f26, f33, f23) | error | silent (FN) | **In scope**: same shape as the fix but the helper assigns a literal. With `set v $x` and `h {a b} 1` it warns (x28, TP). The literal-value helper falls back to silence-everything (#2885 behaviour). |
| P3 | `proc h {l x} {...set v $x}` ... `catch {h {a b} 1}; puts $a` (x25) | runs | W210 `a` (FP) | In scope (call inside catch). Arguably a defensible "may not have run" warning, but f25 (literal value) is silent, so behaviour is inconsistent. |
| P4 | `set names {a}; h $names; puts $b` (f14/x14); `h {::gx}; puts $gx` (x15); `h {a(x)}; puts $a(y)` (x18) | error | silent (FN) | In scope but conservative by documented design (computed list, qualified name, array element widen). Not false positives. No invented write: reads of the listed name stay silent, as required. |
| P5 | literal list inside the helper body: `proc h {} {foreach n {a b} {upvar 1 $n v; set v 1}}; h; puts $c` (f02, f04, f08 for+lindex, f10 `uplevel 1 [list set $n 1]`, f06 lmap) | error | silent (FN) | Out of the PR's stated scope (list literal at call site). Matches the task's headline shape (`foreach n {a b}` inside the helper), which C10 still leaves silent. |
| P6 | arg-list `lmap` (f43), `foreach {n m}` pairs (f45), `uplevel 1 [list set $n 1]` (f47), `for`+`lindex` (f49), `break` before write (f29), write-then-unset (f21), recursion (f31), conditional write (f19), `upvar #0` (f12 is TP) | error | silent (FN) | Not covered by the PR's documented `foreach name $names {upvar..; set..}` shape. Only f43/f45/f47/f49 use `$m`/`$n` values, so they are not just P2. |
| P7 | f30 on 8.4 only: `incr ::depth` on an unset global errors in 8.4 (`can't read "::depth"`), not the target read | error (wrong variable) | silent | Fixture artefact: counted as an FN on 8.4 only, otherwise ignore. |

## 4. Conclusions
- Counts claimed by the chunk reproduce exactly; CLI and LSP agree everywhere; no suppressed W210 rows.
- Real TPs for the target shape exist, but only for a formal-valued assignment (P2).
- P1 weakens the duplicate-formal evidence (bound-first W210 is a false positive).
- No other regressions found: the 29 in-scope determinate TNs include every listed/qualified/bare-word/catch-free case.
- Untested: traces, `upvar` with an explicit level other than 1, and the PR's own claims about aliases (not probed).
