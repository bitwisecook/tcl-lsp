# Current `rust` against shipped v2.2.7 (22 December 2026)

CLI only. `v227` is the published `tcl-x86_64-unknown-linux-gnu` asset (`2.2.7+gcdf9d6e1`). `head` is a release build of `1f5eb3ea6` (`2.2.7-1129+g1f5eb3ea`). The LSP was not checked.

W210 results, identical under `--dialect tcl8.6` and `tcl9.0`:

| Fixture | v2.2.7 | `1f5eb3ea6` |
| --- | --- | --- |
| #3084 `upvar` helper called in `catch` | silent | 2:36 `a` |
| #3144 computed tcltest constraint | silent | 3:54 `x` |
| #3145 second `test` in a loop | silent | 5:12 `i` |
| #3153 `regexp` in `while`, `interp alias` in the file | silent | 3:14 `g1` |
| #3154 `foreach ... break` after `regexp -indices` | silent | 5:20 `subStart`, 5:30 `subEnd` |
| control, a genuine unset read | 1:17 `nope` | 1:17 `nope` |

tclsh 8.6.18 runs all five without error. #3145 is therefore also new since v2.2.7 in this form, although the issue describes the pattern as older.

Real code: #3153 appears at `samples/tcl/09_long_code.tcl:186:21` and #3154 at tcllib `textutil/split.tcl:76:13` and `77:55`. v2.2.7 is silent on both.

A random tcllib 2.0 sample under `tcl8.6` gave 137 files that finished on both builds (260 were drawn; the run hit its time limit). W210: 40 gone, 8 new. The new ones are `split.tcl` (2, #3154), `imap4.tcl` (4, filed as #3228) and `math/bignum.tcl:295:12` and `326:12` (2). The `bignum` reads follow a `switch` with no `default`, so W210 is defensible there.
