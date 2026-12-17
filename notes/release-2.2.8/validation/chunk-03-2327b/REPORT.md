# Validation of #2327 fix-forward (PR #3082, rust c2241595): chunk-03-2327b

**Verdict: PARTIAL.** The reported cases reproduce clean (825/825, 100/100) and 213 of my 214 new fixtures pass on all 25 release x profile cells. One in-scope hole remains: O125 still sinks a store past a write in the *header of a nested `if`/`switch`* when that header both reads and writes the variable.

## Binaries
- rc: `/home/user/rc/target/debug/tcl`, mtime 2026-12-17 02:24:07Z (`git log` shows c2241595 "Merge pull request #3082").
- pre-fix build: `/tmp/claude-0/s/252694261972/scratchpad/tcl-pre3072`, mtime 2026-12-16 23:08:43Z (d457b2d0). Weak baseline: it does not sink the plain `if {$c} {puts $x}` case in profile `full`, so it is only used to say "also fails there".
- tclsh 8.4, 8.5, 8.6, 9.0 and 9.1: `~/.local/bin/tclsh8.4` to `tclsh9.1` (wrapper scripts to source-built tclsh under `/home/user/tcl-lsp/tmp/`).

## Part 1: reproduction
- `chunk-03/run.py`, copied to `p1/` and run unmodified apart from its scratch path: **2327: 825 cells, 0 mismatches**. The 2952 block (750 cells) also has 0 mismatches. See `p1/results.json`.
- `2327/replay.sh` (4 witnesses x 5 x 5): **total=100 changed=0**.
- Harness notes:
  - `run.py` writes its fixtures and `results.json` next to itself, so running it in place overwrites the chunk's evidence. I ran a copy.
  - The "gone/kept" expectation checks only look at the O125 *code* being present. They don't check that the store moved to the right place.
  - Its `missed-expect 15` for 2327 is `control-sink-cond-other-var` (store, `set y 0`, then `if {[incr y] > 0 && $c}` with x used only in the arm). It never sinks in full, aggressive or default. That is a missed optimisation caused by the header writing a different variable, not a wrong result.
  - All the `-write`/`-cond` fixtures have the write in the *first-level* decision of the sink target, or earlier. None puts a read-modify-write in a *nested* decision's header, which is exactly the hole below.
  - `replay.sh` and `run.py` never compare more than stdout, stderr and exit status. That is fine for this bug class.

## Part 2: new controls (`run.py`, `fx/`, `results.json`)
- 214 fixtures, each a small proc that prints, called with c = 0, 1 and 5. 117 distinct bodies are wrapped in `if`, `switch`, `elseif` and nested-`if` templates, plus 18 hand-written programs. 176 fixtures are write-hidden-in-X ("W", sinking is unsafe), 38 are negatives ("N", sinking is legal).
- Coverage: for init/test/next/body, while test (incr, set, bare expr), foreach with multiple lists and x as loop variable, lmap, dict for, dict update, dict with, try on/trap/finally with result and options variables naming x, catch with result and options variable x, eval and uplevel 0 (braced, quoted, built), upvar 0 aliases (set/incr/nested), lassign, scan, regexp, regsub, incr/append/lappend/lset at depth 1 to 3, unset (nested, in catch, in loop; checked with `info exists`), `[set x]` or `[incr x]` in list, string, format, subst, array-index and time arguments, bare `expr {[incr x]}`, `switch -regexp -matchvar x`, inner switch arms and subjects, apply (inner-frame negative and `upvar 1` positive), if/elseif chains, nested if in the target arm, global x, array element x(a), a read trace, callee `upvar 1`.
- 214 x 5 releases x 5 profiles = **5350 cells. 5345 are valid** (original runs cleanly). The 5 invalid cells are `hand-trace-write-var` on 8.4 (the fixture uses `apply`, absent in 8.4); orig and opt behave identically there. **15 mismatches, all one fixture** (`hand-write-in-switch-subject-and-arm`, 5 releases x full/aggressive/default). Readability and standard never rewrite with O125, so all their cells match.
- Every other W body is safe: 4385 of the 4400 W cells match, including every `catch`/`try`/`foreach`/`while`/`for`/`lmap`/`dict`/`eval`/`uplevel 0`/`upvar 0`/`lassign`/`scan`/`regexp`/`regsub`/`unset`/`matchvar` variant.

### How often O125 fires
- Whole run: 1119 of 5350 cells carry an O125 note. By profile: readability 0, standard 0, full 348, aggressive 423, default 348.
- Negatives, so it is not simply disabled: in full, aggressive and default, O125 fires on 149 of 190 N cells each (78%). 31 of the 38 N fixtures fire.
- N fixtures that never sink (all conservative, none wrong): `apply-inner-frame-set`, `apply-inner-frame-incr`, `neg-uplevel-global`, `hand-two-vars-one-write`. The apply negative is the one you asked about. The fix treats an `apply` body as possibly writing x (or the optimiser doesn't sink there), so a legal sink is missed. Output is still correct.
- W bodies still sink when the write is actually after the first read: 60 of the W fixtures sink in some cell (for example `incr x` as the first arm statement, where the store lands just before the `incr`). All of those match tclsh.

## Problems

### 1. IN SCOPE (O125 sinks past a write): nested decision whose header reads and writes x
The target arm contains an `if`/`switch` whose condition or subject does `[incr x]` or `[set x ...]`, and x is used only in that decision's arms. O125 descends into the inner arms and prepends the store there, after the header already ran. The header's write is not checked (`statement_may_write_var` appears to cover only statements before the first read, and the first read is the header itself).

Minimal repro:
```tcl
proc p {c} {set x [expr {$c*2}]; if {$c} {if {[incr x] > 5} {puts big} else {puts "x=$x"}} else {puts none}}; p 1
```
- tclsh 8.6 and 9.0: `x=3`. Optimised (full): the `set x` is moved into the inner else arm, so `incr x` runs first on an unset x. Result: `x=2`. On 8.4 the optimised code errors with `can't read "x"`.
- Also fails with: `switch -- [incr x] {3 {puts three} default {puts "x=$x"}}` as the nested decision (inside an `if` or a `switch` arm; orig `three`, opt `x=2`); `[set x 9]` as the header (orig `big 9`, opt `big 2`); an extra nesting level; an `elseif` arm.
- Release and profile: all 5 releases, profiles full, aggressive and default.
- Pre-fix build `tcl-pre3072`: **fails the same way**, so it is not a regression from #3082, but #3082 does not fix it. Hand-confirmed above on 8.6 and 9.0 with the rc build, the pre build and tclsh; the pre output is byte-identical to the rc output.
- Control: the same `if {[incr x] > 5}` as the *first-level* decision (not nested in an arm) is handled correctly (`x=3` on 8.6 and 9.0), which is why the old harness missed it.
- Fixture: `fx/hand-write-in-switch-subject-and-arm.tcl` (15 failing cells). More repros are in the scratchpad `m/` dir (a, b, d, e, f, g, h).

### 2. OUTSIDE THE FIX (missed optimisation, not wrong output)
- Negatives that never sink: the apply-inner-frame cases, `uplevel #0 {set x ..}` (global x, different variable), and `two-vars-one-write` (a write to y blocks sinking of x). `control-sink-cond-other-var` from the chunk's own harness is the same kind. Output is correct in all of them.

## Files
`run.py` (generator and runner; `python3 run.py --jobs 4 [--only substr] [--nopre]`, about 50 min with the debug build), `results.json` (per cell: stdout, stderr, rc for orig and opt, optimised source, O125 flag, pre-fix match), `fx/` (214 `.tcl` fixtures, named `body.template`), `p1/` (Part 1 harness copy and results), `run.log`.
