# Validation of #2307 / C49 (PR #3072) at rust 13bd4b78

**Verdict: PASS for the fix's scope; PARTIAL for the neighbourhood.** No miscompile of a final-command store
was found. Nesting, `switch` fall-through, `try`/`finally`, `catch`, `apply`, TclOO and computed calls all kept the
implicit result. Two separate O126 bugs (not final-command stores) were found, listed below.

Binary: `/home/user/rc/target/debug/tcl`, mtime 2026-12-16 22:31:37Z, detached at `13bd4b78f7`. Tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

## 1. Chunk replay (rerun from a scratch copy)
`replay.sh` on its 7 fixtures: total=175 changed=0 (175/175 match). The script has no loop-variable clobbering
(outer `f`, `r`, `prof`; inner loops use `v`, `k`). The unused/overwritten controls still lose the dead store.

## 2. Own fixtures (`fx/`, 24 files; `run.py`, `results.json`)
24 fixtures x applicable releases (`# min` gating) x 5 profiles = 555 cases. Each calls the proc(s) and prints the result.
Compared: stdout, stderr, exit status (error-trace `line N` normalised, plus `opt.tcl`->`orig.tcl`; 12 extra cases differ only in line numbers, `strict_ok` in results.json).
**534 / 555 match, 21 mismatch**, all from two O126 bugs. Coverage: `set`/`incr`/`append`/`lappend`/`dict set`/`lset` final; if/elseif/else arms; switch (plain, -regexp, fall-through `-`); catch; try/finally; while/for/foreach; uplevel/eval; nested if-in-switch-in-if; trailing comment/blank; apply; TclOO; return controls; dead-store controls; calls through `$c`.
Rewrites that fired: O100, O101, O102, O103, O104, O107, O109, O125, O126, O130 (per case in results.json).

## 3. Mismatches (all O126, none in the final command)
| # | Minimal repro | Releases/profiles | In scope? |
|---|---|---|---|
| A | `proc p {y} { set r 0; switch $y { a { set r A } default { incr r 3 } } }; puts [p a][p b]` : O126 deletes `set r 0`, so `incr r 3` fails with "no such variable" (orig `A3`) | 8.4 only (8.5+ sinks the store with O125 first); full, aggressive, default | No. The deleted store is not the final command. O126 treats a read-modify-write `incr`/`lappend` in a switch arm as a pure write. (f06, f11 on 8.4) |
| B | `proc p {y} { set r 0; switch -- $y { y - z { set r YZ } default { lappend r d } }; puts $r }; puts [p y][p w]` : orig `YZ` / `0 d`, optimised `YZ` / `d` | 8.4 to 9.1; full, aggressive, default | No. A fall-through `-` arm defeats O125 and O126 then drops `set r 0` that `lappend` reads. Same shape with the switch final: `proc p {y} { set r 0; switch -- $y { y - z { set r YZ } default { lappend r d } } }` gives `YZ` / `d` instead of `YZ` / `0 d`. (f20) |

A and B may predate the fix, but I could not build the parent commit to confirm. Neither deletes a final-command store. Worth a new issue on O126 and read-modify-write commands in switch arms.

## 4. Missed eliminations among the legal controls (conservative, not wrong)
- `proc q {x} { if {$x} { set t 1; set t 2; incr r $t } ... }` : the dead `set t 1` inside an arm is kept (f17).
- `apply {{x} { set r $x; set r 9 }} 1` and the other lambdas: no O109/O126 at all (f13).
Controls that were eliminated as required: f15 (`set a 1; set a 2; return $a`), f16, f01 `q` and f12.

## 5. Original symptom (title: O107 with O101 producing `for {} {0} { }`)
Not split off. It was fixed before this chunk: the issue comments of 2026-11-07, 2026-12-08 and 2026-12-11 record that
all four `for` words now survive, leaving only the C49 remainder that #3072 fixes. Rechecked here: the exact issue
program (f19 `q`; full profile shown, 8.6) emits `for {} {0} {} {  }`, accepted by every tclsh, and the result is `1` as before.
PR #3072 touches only elimination.rs, the O108/O109/O126 KCS docs and tests; it has no O101/O107 change.
