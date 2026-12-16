# Chunk 02 product replay for #2954

The [C213 CLI candidate table](c213-d7dc207-cli.tsv) records all 85 case/profile pairs on `d7dc207`. The probe required a fresh binary, included suppressed diagnostics and selected W210. The candidate reports a read on every failing reference pair, including the missing element in Tcl 8.4 and both order and frame controls. It is quiet on every successful [native reference pair](../../release-2.2.8/c213/tcl-results.json).

Both tables are pre-merge evidence.

Fresh paired probes on the exact `4490826` product report W210 on the
explicit `$absent` in the [rebound `incr` control](../chunk02-native/supplemental/C220/rebound-explicit-read.tcl).
The Tcl 8.6 CLI starts at 2:6 and settled LSP covers 1:5–1:12 (zero-based).
There are no suppressed W210 rows. Both surfaces also report the existing
W212 on the same operand, a separate diagnostic.

The destructive-read control `unset missing [set witness target]` retains
W213 on `missing` at CLI 1:7 in a fresh Tcl 8.6 probe. Two existing additional
W213 rows are also present. The 56-fixture synced replay is in progress.
