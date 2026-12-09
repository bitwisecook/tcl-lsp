# #2441, group 6: W210 misses the variable of a loop over an empty list

Cases `f0`–`f10` (1-based positions below). `oracle.txt`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (`lmap` from 8.6).

| case | shape | Tcl | base / red W210 | green W210 |
|---|---|---|---|---|
| f0 | report: `foreach x {} {}` in a proc (not called), `foreach y {} {}; puts $y` at top level | `can't read "y"` | – | 4:10, 7:6 |
| f1 | report, `p` called | `can't read "x"` | – | 4:10 |
| f5 | `lmap x {} {}; puts $x` | error (8.6+) | – | 3:10 |
| f6 | `foreach {x y} {} {}; puts $y` | error | – | 3:10 |
| f7 | empty loop, then `if {$c} {set x 1}` | error on `p 0` | – | 4:10 |
| f8 | `set l {}; foreach x $l {}` (solver-proven empty) | error | – | 4:10 |
| f2 | `set x 1` before the empty loop | 1 | – | – |
| f3 | `foreach x {a} {}` | a | – | – |
| f4 | `foreach x $l {}` with an unknown list | a | – | – |
| f9 | `set x 2` after the empty loop | 2 | – | – |
| f10 | `info exists x` after the empty loop | 0 | – | – |

`base-cli.txt` is the base binary (79857da2); `red-cli.txt` is this branch with the source fix stashed; `green-cli.txt` is
the fix (`tcl_probe.py diag --dialect tcl8.6 --dialect tcl9.0 --require-fresh --show-suppressed --oracle`).
`green-lsp.txt`: settled LSP (`tcl_probe.py lsp diagnostics --settle --require-fresh`), 0-based, agrees.

Owner: the existence rung already holds the loop variable `Unbound` at the version the empty loop establishes (I230 reports
the empty list). `build_phi_undef_index` read every statement definition as a real one, so the trace never saw the kill. It
now asks `FunctionUnit::existence(symbol, ExistencePoint::Version(version))` for each definition and records an `Unbound`
one as killed, as it records an `unset`. No new prover: the rung's fact is reused.

Red, then green (branch `claude/group6-2441`, base rust b91eb085), source fix stashed for red:

    cargo test -p tcl-cli --test value_transfers_cli diag_reads_the_variable_of_a_loop_over_an_empty_list
      red:  tcl8.6 ... left: []  right: [4, 7]   FAILED;  green: ok
    cargo test -p tcl-lsp-server --test e2e foreach_empty_literal_leaves_its_variable_unset
      red:  left: {}  right: {3, 6}              FAILED;  green: ok

Corpus: `corpus.txt`, 80 tcllib-2.0 / Tcl 8.6.18 and 9.0.5 / Tk 8.6.18 library files with `foreach`/`lmap` loops
(< 1200 lines), including `struct/record.tcl`, which loops over a literal `{}`. `w210diff.sh` (W210/W213 rows, `tcl diag
--json --dialect tcl8.6`) base 79857da2 vs fix: no differences; the same script on `f1.tcl` shows the new W210.

Commit 213aaa0d.
