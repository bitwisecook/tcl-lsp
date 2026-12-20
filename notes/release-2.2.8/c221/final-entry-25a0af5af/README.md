# Exact C221 entry checkpoint 25a0af5af

Fresh CLI and LSP binaries from an isolated checkout at
`25a0af5af29c21111ebbc15fa6d665c8f8a0a608` matched all 45
[pinned native runs and 90 diagnostic rows](workspace.tsv) from the
[portable workspace replay](../workspace-replay.py). The CLI and settled
LSP each retain one W220 for the two-file ordinary absolute source.
They suppress W220 for immediate and delayed rebinding, the
runtime-dependent relative source, and all five incoming entry routes.
The CLI probes pass the incoming driver and the file it enters as two
explicit inputs. The [raw output](raw/) includes the freshness check.

All seven [watched-delete unit tests](../watched-delete-c6aa57342/watched-delete-25a0af5af.log)
pass after rebuilding the source database crate without the obsolete map
import. The earlier closed-entry build also passed all 70 CLI diagnostic
tests and 225 pinned optimiser outcome comparisons. Those compiler and
CLI semantics are unchanged by the watcher order and import follow-ups.

This is the proposed integration checkpoint for #3217. The clean
merged replay and issue closure remain pending.
