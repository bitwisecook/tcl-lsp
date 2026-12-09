# #2335, group 6: W210 on a merge read after code the module cannot see

Cases `u0`–`u4` (should be silent) and `c0`–`c6` (controls), 1-based positions below. `oracle.tcl` defines `foo` as
`set ::g 7`, clears `argv` and sources the case; `oracle.txt`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0, all agree.

| case | shape | Tcl | red W210 | green W210 |
|---|---|---|---|---|
| u0 | report: `foo`, then `while` reading `g` before setting it | 7;1 | 3:10 | – |
| u1 | `foo`, `if {...} {set g 1}`, `puts $g` | 7 | 3:6 | – |
| u2 | `foo`, `foreach` reading `g` before setting it | 7;1 | 3:10 | – |
| u3 | `foo; puts $g` (already silent) | 7 | – | – |
| u4 | `foo`, loop with an inner `if` set before the read | 7;1 | 4:10 | – |
| c0 | loop with no `foo` | can't read "g" | 2:10 | 2:10 |
| c1 | `foo` inside the loop, after the read | can't read "g" | 2:10 | 2:10 |
| c2 | `foo; unset -nocomplain g`, loop | can't read "g" | 4:10 | 4:10 |
| c3 | `foo` on one branch only, loop | can't read "g" | 3:10 | 3:10 |
| c4 | proc: `foo` (not a sourced file), loop | can't read "g" (`foo` sets `::g`) | 4:14 | 4:14 |
| c5 | `if {...} {set g 1}; puts $g`, no `foo` | can't read "g" | 2:6 | 2:6 |
| c6 | `foo`, `if {...} {unset g}`, `puts $g` | 7 here; errors when the branch runs | 3:6 | 3:6 |

`red-cli.txt` is this branch with the source fix stashed; `green-cli.txt` the fix (`w210.py`: `tcl_probe.py diag --dialect
tcl8.6 --dialect tcl9.0 --require-fresh --show-suppressed --oracle`). `green-lsp.txt`: settled LSP (`tcl_probe.py lsp
diagnostics --settle --require-fresh`), 0-based, agrees with the CLI.

Owner: the unseen-call suppression (`UndefSuppression::unseen_call_before`) only covered a direct version-0 read. A read of a
merge whose operand is the entry binding went through `PhiUndefIndex::build`, which took the version-0 operand as an undef
origin. The walk now skips a version-0 operand whose incoming edge an unseen-call site precedes (same block before its end, or
a dominating block), from the same `collect_unseen_call_sites` list the emitter uses (`PhiUndefCtx::unseen_calls`). Killed
(`unset`) and bypassed origins are untouched (c2, c6), as are calls on one branch (c3) or after the read (c1), and a procedure
still treats only a sourced file as able to set its locals (c4).

Residual, left as pinned: `if {$argc} {set g 1}; foo; puts $g` still warns. The call sits after the merge, in the read's own
block, so no edge into the merge follows it; the read is of the merge version, not version 0. The existing unit test lists it
as flagged. Silencing it needs a per-use check that the only undef origins are version 0, which the per-version memo cannot
give.

Corpus: `corpus.txt`, 141 files under 1500 lines (the #2441 set plus tcllib modules, Tcl 8.6.18 library and tests, Tk
8.6.18 library files with a top-level loop or `if`). `w210diff.sh` (W210/W213 rows, `tcl diag --json --dialect tcl8.6`) base
79857da2 vs fix: two files change, both reads of a merge after code the module cannot see (`corpus-diff.txt`):

- `tcllib-2.0/modules/mkdoc/mkdoc.tcl:401` `$code` in a `while` after `source $filename` in the same procedure. The sourced
  file runs in the procedure's frame; a direct read after it was already silent.
- `tk8.6.18/library/demos/states.tcl:25` `just` in a `foreach` after `positionWindow $w`, a command the file does not define
  (the widget demo defines it) at the top level.

Red, then green (branch `claude/group6-2335`, base rust 709c27f2), source fix stashed for red:

    cargo test -p tcl-compiler --lib a_read_after_code_the_module_cannot_see_is_no_read_before_set   red FAILED; green ok
    cargo test -p tcl-cli --test value_transfers_cli diag_reads_a_merge_after_code_the_module_cannot_see   red FAILED; green ok
    cargo test -p tcl-lsp-server --test e2e loop_merge_after_unseen_call_silent   red FAILED; green ok

Commit 0d9e5138.
