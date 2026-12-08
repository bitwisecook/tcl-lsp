# C151 — `upvar` of a variable to itself is not rejected (standalone and TclVM)

Found by group 11 while reviewing #2311 (2026-12-08). Script: `C151/self-upvar.tcl`.

C 8.4.20 through 9.1.0 raise `can't upvar from variable to itself` (`TclPtrMakeUpvarIdx`) for
`upvar 0 gx gx` at the global level, `upvar 0 z z` inside `namespace eval`, and `upvar 0 a a` in a proc.
`upvar 1 gx gx` from a proc called at the global level is fine (row K).

- Standalone `run_script` at rust 79857da2, and with the #2311 fix: `F:0:`, `G:0:`, `H:0:` on every
  release. The link is accepted silently.
- tclvm at rust 79857da2: `variable "gx" already exists` (and `"z"`, `"a"`) on every release. The command
  fails, but with the wrong message.

Outputs are in `C151/out/` (`c-R`, `sa-base-R`, `sa-fix2311-R`, `tclvm-R`).
