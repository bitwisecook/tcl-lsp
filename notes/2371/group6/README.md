# #2371 — group 6

Cases c0–c5 (`oracle.txt`): pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 raise `can't read "x"` for c0
(exact report), c1 (`unset -nocomplain`) and c2 (`return $x`), and run c3 (guard only), c4 (unset before the
guard), c5 (unset then set inside the guard).

Baseline rust 79857da2 (`base-cli.txt`, fresh CLI tcl8.6/tcl9.0): no W210 on c0–c2; controls clean.

Archived draft `worktrees/tcl-guard-unset-2371.patch` (= `patches/2371/candidate.patch`, base 559c1d2a,
Cargo never run): its two dataflow.rs hunks apply cleanly to rust 0f9271d8. Each guard exemption (statement
read, guarded `return`) now yields to the existence rung's `Unbound` point fact. Re-validated on branch
`claude/group6-2371` with the extended cases above and a settled-LSP regression.
