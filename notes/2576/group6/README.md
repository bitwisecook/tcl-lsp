# #2576, group 6: W210 on `return $msg` after a helper whose `upvar` target is computed

The reporter's follow-up (the original report was clean). `ldset {opts msg} -to {}` runs `upvar $var variable` over each
name it is handed, so it may write any variable of its caller; `fu.dynamic_names.writes` already silences W210 for every
statement read in such a procedure, but `emit_return_phi_undef_w210` ignored the fact, so `return $msg` still warned where
`puts $msg` did not. `oracle.txt`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 agree on every case (both calls of each run).

| case | shape | Tcl | base W210 (1-based, `red-base-cli.txt`) | fix |
|---|---|---|---|---|
| a0 | the report: `ldset {opts msg}`, loop, `if {[llength $opts]} {append msg …}`, `return $msg` | `some text`, empty | 18:5 | – |
| a1 | `append msg` on every path | runs | – | – |
| a2 | a0 without the loop | empty, empty | 14:5 | – |
| a3 | `ldset {opts}` only: `msg` really unset on the empty path | `some text`, `can't read "msg"` | 18:5 | – (trade-off) |
| a4 | a0 without the `if` | runs | – | – |
| a5 | a2 with `puts $msg` | empty, empty | – | – |
| a6 | a2 with `set r $msg; return $r` | empty, empty | – | – |
| c0 | no helper: `if {$c} {set msg x}; return $msg` | `x`, `can't read "msg"` | 5:12 | 5:12 |

Fix (branch `claude/group6-2576`, base rust 709c27f2): `return_read_fires_w210`, the per-read test of
`emit_return_phi_undef_w210`, declines every read on `fu.dynamic_names.writes`, as `emit_read_before_set_diagnostics`
does. (A first version returned early from the emitter; clippy's `too_many_lines` refused it at 103/100.) a3 becomes silent, as a statement read there already
was; telling a3 from a0 needs the helper's written names from its argument list, which W210 tracks for no read.

Red, then green (red checks out `dataflow.rs`; `red-green.txt`):

    cargo test -p tcl-cli --test value_transfers_cli diag_reads_no_return_after_a_computed_upvar_target   red FAILED (`left: [(15, 5)]`); green ok
    cargo test -p tcl-lsp-server --test e2e a_computed_upvar_target_silences_a_return_read_end_to_end   red FAILED; green ok

Green probes: `green-cli.txt` (`tcl_probe.py diag --dialect tcl8.6 --dialect tcl9.0 --require-fresh --show-suppressed
--oracle`) and `green-lsp.txt` (`tcl_probe.py lsp diagnostics --settle --require-fresh`, fresh server) agree: W210 only on
c0 (CLI 5:12, LSP 0-based 4:11).
