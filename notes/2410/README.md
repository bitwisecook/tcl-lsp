# #2410: a callee's write through a caller link is a global write

Fixed by PR #3079, merged at `rust` `4adbb261` (chunk 03). `GlobalWriteInfo` now records the place a caller-link argument names (`bump ::g`, a caller's `upvar #0` alias, `twice ::g` → `bump w`), and keeps link-only names in `linked`, so the interprocedural transfer keeps its exact `Bind`.

Replay: clean checkout of `rust` `4adbb261`, debug `tcl`. `replay.sh` runs the issue's seven programs (`fixtures/`, including the `global g` control) on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 under the readability, standard, full, aggressive and default profiles. It compares stdout, stderr, the exit status and the result through `source`.

Result: 175/175 match (`replay-4adbb261.txt`), and `set g 1` survives in every full-profile rewrite.
