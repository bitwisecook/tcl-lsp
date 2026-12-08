# #2371 — group 6

Cases c0–c7 (`oracle.txt`): pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 raise `can't read "x"` for c0
(exact report), c1 (`unset -nocomplain`), c2 (`return $x`), c6 (unset inside the guard, read after the `if`)
and c7 (`$c && [info exists x]` guard, `p 1`), and run c3 (guard only), c4 (unset before the guard), c5 (unset
then set inside the guard).

Baseline rust 79857da2 (`base-cli.txt`, fresh CLI tcl8.6/tcl9.0): no W210 on c0–c2; controls clean.
c6 and c7 on the same base binary: only I230 (line 3), no W210 — the phi incoming from the guarded
block is exempted by name in `helpers.rs` (`PhiUndef` walk), the third copy of the same guard exemption.

Archived draft `worktrees/tcl-guard-unset-2371.patch` (= `patches/2371/candidate.patch`, base 559c1d2a,
Cargo never run): its two dataflow.rs hunks apply cleanly to rust 0f9271d8. Each guard exemption (statement
read, guarded `return`) now yields to the existence rung's `Unbound` point fact; the draft missed the third
copy (phi incoming from a guarded predecessor, c6/c7), which now yields to the rung's exit fact the same way. Validation on branch
`claude/group6-2371` (extended cases above, settled-LSP regression): pending.
