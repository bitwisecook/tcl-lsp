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
import. The [watch and source-evidence end-to-end test](watched-source-e2e.log)
also passes against the exact freshly rebuilt server. The earlier
closed-entry build passed all 70 CLI diagnostic tests and 225 pinned
optimiser outcome comparisons. The watcher order and import follow-ups
preserve those compiler and CLI semantics.

Both exact local gates pass with a clean worktree.
[`make rust-check`](rust-check.log) · [`make prep-pr`](prep-pr.log)

Independent review of the final watcher delta found no new lock cycle or
stale settled diagnostics. The orphan update releases the document guard
before waiting for Salsa, and pending buffers still await retirement of
their old source handles.

This is the gated integration checkpoint for #3217. The published PR
still points to `78c3e0c04`. The checkpoint is six commits ahead with no
divergence and contains `rust` `db753102c`. Publication, exact CI and
review, and the clean merged replay remain pending.
