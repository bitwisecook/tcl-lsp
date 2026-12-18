# C140: replay on clean `rust` `f8ff63d6`

C140 was fixed by the shared W105 emitter in PR #2889, merged at `d9257190`. This replay uses a clean debug build of `f8ff63d6` with `--require-fresh`. The CLI reads `--code W105 W101 W301` and the LSP reads settled `publishDiagnostics`.

- **`sub.tcl`:** the issue's nested cases now draw W105 alongside W101 or W301:
  - `set s [eval "puts $x"]` at 3:17
  - `set r [eval +$x]` at 4:17
  - `set t [uplevel 1 "puts $x"]` at 6:22
  - `puts [catch "puts $x"]` at 7:17

  The top-level controls at 2:10 and 5:10 are unchanged. The CLI and settled LSP agree, with 11 diagnostics each.
- **`top.tcl`:** W105 covers every unbraced body at top level and inside `[...]`. The `eval [list …]` and `eval $x` controls draw W101 only. The CLI and LSP agree.

Verified complete.
