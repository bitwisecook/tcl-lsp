# #2374 — group 6

Cases e0–e15 (`oracle.txt`, pinned 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0). Raise `can't read "a(j)": no such
element in array`: e0 (the report; `catch {p} m; puts $m` prints it), e1 (`set a(k) 1; puts $a(j)`), e8 (top
level), e12 (computed read `$a($n)`), e15 (`unset a(k)` then read). Run: e2 (same element), e3 (`array set`),
e4 (computed write), e5 (`upvar` to an array holding `j`), e6 (`global`), e7 (a proc that `uplevel`s
`set a(j)`), e9 (`info exists a(j)` guard), e10 (`lappend a(j)`), e11 (`foreach a(j)`), e13 (`if {$c} {set
a(j) 1}`, `p 1`), e14 (`array default`, 9.0/9.1; 8.x lack the subcommand).

Baseline (`base-cli.txt`, base binary 79857da2, fresh CLI tcl8.6/tcl9.0): no W210 on e0, e1, e8, e12; W210 on
e15 only (the killed-element path). Cause: `array_base_may_be_defined` exempts every element read once the
base has any definition; `unbound_element_base` only overrides it for a version > 0 the rung holds unbound.

Fix on `claude/group6-2374` (base rust e12a99ba): a literal element read (no `$`, `[` or `\` in the index; no
`array default` on the base) that the base exemption skips still reports at each read whose existence point
fact is `Unbound`. The rung enters an element of an unlinked, non-parameter array unbound and clobbers every
element on a whole-array, computed or unseen write, so this reuses its per-element fact; a computed element
read (e12) keeps the array fallback, as the issue asks.

## Red, then green (branch `claude/group6-2374`, base rust e12a99ba)

Red (source fix stashed, tests kept):

    cargo test -p tcl-cli --test value_transfers_cli diag_reads_an_element_no_write_made
      tcl8.6: proc p {} {...}  left: []  right: [3]           FAILED
    cargo test -p tcl-lsp-server --test e2e element_no_write_made_is_read_before_set
      left: {}  right: {2}                                     FAILED

`red-cli.txt` (red build) matches `base-cli.txt`: no W210 on e0, e1, e8, e12; W210 on e15.

First green attempt: the CLI test failed on its `array set a {j 1}` control (`left: [3]`). `as1`–`as3` showed
why: an `array set` or computed-key write fans a may-definition to every element the function names and reads
each one's prior version for liveness alone (`SsaStatement::may_defs`); the rung holds that prior unbound, so
the statement itself drew W210. Element-point mode now skips a use at a statement that may define that element.

Green (`green-cli.txt`, `green-lsp.txt`): W210 on e0 3:36, e1 3:10, e8 2:6 and (as before) e15 4:10, 1-based;
every control and as1–as3 clean on tcl8.6 and tcl9.0; settled LSP the same 0-based. e12 (computed read `$a($n)`)
stays unreported: the array fallback the issue keeps for a computed element.

Commit 17628d97.

Corpus: `corpus.txt`, the 62 tcllib-2.0 / Tcl 8.6.18 and 9.0.5 / Tk 8.6.18 library files (< 1500 lines) that read a
literal element `$a(j)` of an array they also `set a(k)` with another literal key. `w210diff.sh` (`tcl diag
--json --dialect tcl8.6`, W210/W213 rows) base 79857da2 vs the fixed binary: no differences. Sanity: the same
script on e1.tcl reports the new W210, and the corpus files parse with diagnostics present.
