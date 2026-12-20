# Independent settled LSP replay at 15aaff049

Built `tcl-lsp-server` in an isolated worktree at the exact PR head
`15aaff049014742e09b7731d3897d1bed887ff47`. For each of the five Tcl dialects,
ran the [portable fixtures](../../../workspace-replay.py) with
`tcl_probe.py lsp diagnostics --settle --require-fresh`. Each incoming
case occupies its own workspace directory with `main.tcl`, `lib.tcl` and
its driver. The ordinary absolute-source control has only `main.tcl`
and `lib.tcl`.

The [settled matrix](settled.tsv) matches 20 of 30 expectations. Every
ordinary positive reports one W220. Each direct, command substitution
and procedure driver suppresses it. For an alias to `source` and for
`eval $script`, the first observable store still receives W220 at
zero-based 1:15 on each dialect. All five pinned Tcl interpreters run
these drivers with output `1`, `2`, `2`, empty stderr and exit 0.
[Native outcomes](../native.tsv)

This leaves Q01.23 and Q00.17 active. The runtime-stable workspace proof
must account for unresolved incoming execution before merge.
