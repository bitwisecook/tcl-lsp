W210 on scripts that commands build, operands, returns, helpers that unset and empty loops (#3471, #3743, #3774).

- `w3.py OLDEST,OLD,NEW COUNT [SEED]`: random programs in procedures, at the top level and in tcltest bodies. `tclsh` 8.6 decides whether the read fails. The last lines compare NEW with OLD. Used: 4,500 programs, seed 7. `SHOW=40` prints more programs, `J` sets the processes.
- `f1.py OLDEST,OLD,NEW`: one certain write of `b` in each form, then a read. `W` is a warning, one letter for each version; `FAILS` marks a read that does fail.

Both call `tcl-NAME diag` from `PATH` and the `tclsh` in `TCLSH`.

297757bf39 against `rust`: lost 69 (68 of them `expr {[scan $c %c r] + $r}` and its like, accepted), new false 31, gained 217, false gone 27.
