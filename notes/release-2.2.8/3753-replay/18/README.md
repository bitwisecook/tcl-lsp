# Replay on merged `rust` 63039a618b (#3753), chunk 18

2026-12-31. `tcl`, `tclvm` and the standalone runtime were built from exactly that commit (development build; the standalone runtime as a release build). Reference: tclsh 8.6.18 for W210, 8.4.20 to 9.1.0 for `info frame`. `r7` is `rust` a059a8b845 (after #3732), `r10` is 63039a618b, `v227` is v2.2.7.

## #3734: repaired

| Part | Programs | v2.2.7 and `r7` | `r10` |
|---|---|---|---|
| 1. A computed name: `[set [pick a]]`, `[set b[pick]]`, `[set [pick a](m)]`, `[info exists [pick]]` | `1a` to `1d` | 4 false W210 | none |
| 2. `set code [catch {foo} err]` in an arm of `switch -glob` and `-regexp` | `2a`, `2b` | 2 false W210 | none |
| 3. Parameters of a `snit::macro`, and the macro of Tcllib's `wip.tcl` | `3e`, `3g` | false W210 on every parameter | none |

- Controls: a variable that is really unset still warns (`1e`, `2e`, `2f`, `3f`). `switch -exact`, a plain `catch`, and snit methods outside and inside a type stay silent (`2c`, `2d`, `3a`, `3b`, `3d`).
- Tcllib: W210 on `var`, `method` and `suffix` in `wip/wip.tcl` 412 and `wip/wip2.tcl` 413 (v2.2.7) is gone. `examples/sasl/saslclient.tcl` has 1 W210, 3 in v2.2.7. The two of this issue are gone.
- Left: `3c`, W210 on `$win` in a method inside `snit::type`. It is not in the issue's text, and v2.2.7 has it too.

## Issues left over from #3732

#3753 changes nothing in them. #3539 was closed after #3748.

| Issue | Still wrong | Verdict |
|---|---|---|
| #2551 | no W210 for a caller's variable in a script that runs in the procedure's own frame (`n6`); nothing for `close $f sideways` (`n9`) | stays open |
| #3008 | `info frame 0`: 3 of 11 programs differ in the standalone runtime (`f4`, `f5`, `g3`), 4 in `tclvm` (also `f2`) | stays open |
| #3093 | no W210 for `unset a(k); array set a {other 2}; list $a(k)` (`1`), and the forms in the issue's last comment | stays open |
| #3126 | no W210 where a write trace unsets the variable (`12`) | stays open |
| #3625 | `tclvm` sources `tcltest.tcl` in 0.7 to 0.9 s in this build, 0.7 s on `r7` | stays open |
| #3673 | no W210 for `if {[catch {open /nx; set x 1}]} {puts bad}; puts $x` (`n7`), nor around `uplevel #0` (`n4`) | stays open |
| #3677 | three missed reads (`n7`, `n8`, `n10`), one false W210 on `time {time {…}}` (`n12`) | stays open |

## Beside the issues

A false W210 that v2.2.7 does not give, on `rust` since #3693 or earlier: `puts [scan $c %c r; set r]`, and the same with `binary scan $e H* r` (`warnings/beside.txt`). Only where both commands stand in one `[…]`; as two statements there is no warning. It is the last W210 in `saslclient.tcl`.

## Files

`warnings/`, `runtimes/`, `times/`: programs. `results/`: output; `BAD` marks a form named above. The scripts take the path of `tcl`, or of `tclvm` and `run_script`, and find `tclsh8.4` to `tclsh9.1` on `PATH`. The snit programs need `TCLLIBPATH` with Tcllib 2.0's `modules`.

## Repeated on `rust` fad9e09c7c (#3775), the last code before the release candidate

`results/fad9e09c7c.txt`. #3734: the same answers, all three parts repaired. The false W210 on `puts [scan $c %c r; set r]` and its `binary scan` form is gone. `saslclient.tcl` keeps its one W210, on `[binary scan $e H* r; set r]` inside a quoted string (v2.2.7 has it too). The W210 forms of #2551, #3093, #3126, #3673 and #3677 are unchanged. The runtimes were not built again.
