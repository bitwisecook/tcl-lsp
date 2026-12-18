# #3010 C141 and C149: clean-build replay of PR #3141 at `rust` `7a35a27d`

The build is clean: target directory removed, then `tcl` and `tcl-lsp-server` built at detached `7a35a27d`. Probes ran with `tcl_probe.py --require-fresh`. The LSP used language id `tcl-irule` and settled diagnostics. Witnesses are in [witnesses/](witnesses).

| Witness | `tcl diag --dialect f5-irules` | settled LSP | `tcl opt --profile full` |
|---|---|---|---|
| `c141.irul`: read only in a later event's `if` condition | no W210/W211/W220 (0 diagnostics) | 0 diagnostics | keeps `set mode 1` and `set mode 2`, no O126/O109 |
| `c141-control.irul`: read in a `log` statement | no W21x/W220 | IRULE5001 hint only | keeps both writes |
| `c149.irul`: `log local0. [call echo [HTTP::uri]]` | IRULE hints only | IRULE hints only | `proc echo` kept, no O124 |
| `c149-assigned.irul`: `set v [call echo …]` | — | — | `proc echo` kept; O127 inlines `$v` |
| `c149-uncalled.irul`: control, nothing calls `echo` | — | — | O124 still fires |
| `c149-tcl.tcl`: plain Tcl `proc a {} { puts [helper] }` | — | — | `helper` kept and folded (O103), not removed |

Regressions on the merge ([tests.txt](tests.txt)):
- the CLI `_3010` tests (2);
- `optimiser_depth`'s `elimination_keeps_a_store_read_in_a_later_event_condition` and `unused_procs_keeps_a_proc_called_inside_an_argument_substitution`;
- the analyser, connection-scope and interprocedural unit tests (10), including the effect-propagation design test.

All pass.

C179 is not included. It is deferred until after the 2.2.8 RC under the steward's A14.1, with the proposal recorded on #3010.
