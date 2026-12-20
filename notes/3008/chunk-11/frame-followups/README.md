# Additional TclVM command-frame controls

The integrated candidate `ba3449fb4` matches the archived C106 direct and
sourced frame controls. The following independent probes differ on pinned
8.6.18, 9.0.5 and 9.1.0. The input is evaluated directly from a file in
both shells. All commands complete successfully and have empty stderr.

- `proc-rename.tcl` exercises the command token after a rename and after
  deletion while its procedure is active. C Tcl reports `::moved` and
  omits the deleted token's `proc` field. TclVM reports `::original` and
  retains the deleted procedure field.
- `compiled-try-subst.tcl` exercises two literal compiled bodies. Both
  commands in C Tcl report depth 2 and type `source`. TclVM reports depth
  3 and type `eval` for both.
- `child-source.tcl` exercises a literal procedure definition evaluated
  by a child command from a file. C Tcl reports `source 2 child-source.tcl`.
  TclVM reports `proc 1 {}`.

See Q11.11 on the whiteboard for the overlapping command-token,
bytecode-frame and child-interpreter owner boundaries for follow-up.
