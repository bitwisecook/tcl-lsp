# C223 and C225 on merged `rust`

Replay of #2911 on a clean debug build of `rust` `ea9518b66edb38d5e61cfd50f00a14c8c1ff35e5` (PR #3544), against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All positions are 1-based.

- [surfaces.tsv](surfaces.tsv): fixtures of `deferred-deletion`, `switch-list` and `target-order` (35) and the original report, on five releases. In all 180 rows the CLI and the settled LSP server give the same W140 positions, and they warn exactly where Tcl raises `could not find interpreter`.
- [replay.tsv](replay.tsv): 253 programs on five releases, 1,265 rows, CLI only. 1,179 agree. 82 are missed warnings, where Tcl raises and W140 stays quiet. 4 are extra warnings, in programs that 8.4 or 8.5 rejects before it reaches the eval (`try` and `{*}`).

The missed warnings are deliberate. The limit applies only where the child is deleted by a called procedure, or earlier in the same procedure body: an eval inside `if`, `foreach`, `while`, `catch`, `try` or `namespace eval` after that deletion draws no W140. After a plain top-level `interp delete c`, those evals still draw W140, as in v2.2.7.

One of these forms did warn in v2.2.7:

```tcl
interp create c
proc drop {} {interp delete c}
drop
if 1 {interp eval c {set y 1}}
```

Tcl raises here. v2.2.7 warned because it read the procedure's body as if it ran where it is written, so it also warned when `drop` was never called, which is wrong. With the procedure written before `interp create c`, v2.2.7 was silent. `rust` is silent in all these cases, except that it warns for a plain eval after the call to `drop`.

[limit/](limit/) holds these programs, with Tcl, v2.2.7 and `rust` `df4f20360` side by side.

Not changed: `if {[interp exists c]} {interp eval c ...}`, with a child the file never creates, still draws W140.

`cases*.py` hold the programs, and some of them write `/tmp/cs/sub.tcl` or `/tmp/cs/inc.tcl`.

```sh
mkdir -p /tmp/cs
python3 replay.py CHECKOUT/target/debug/tcl TCLSH_DIR replay.tsv
python3 surfaces.py CHECKOUT TCLSH_DIR surfaces.tsv FIXTURE...
```
