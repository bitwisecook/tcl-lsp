# C221 watched-delete lock order

On integrated head `78c3e0c04`, both previously existing #1854 tests fail
in exact LSP CI. The [2/3 partition](https://github.com/bitwisecook/tcl-lsp/actions/runs/50638630320/job/156260052460)
reports `the watcher must mark the open buffer as an orphan: Elapsed(())`.
The [3/3 partition](https://github.com/bitwisecook/tcl-lsp/actions/runs/50638630320/job/156260052384)
reports `the watched delete must mark the buffer orphaned: Elapsed(())`.

Each test deliberately delays the Salsa database lock until the watcher
marks the open buffer as orphaned. C221's watched-file disk epoch update
awaited that lock before setting the orphan mark. Both tests establish
the same lock-order violation using different publication states.

Checkpoint `c6aa57342` on `codex/2.2.8-01-2953-entry` establishes the orphan
marks first. Disk evidence is still invalidated before reindexing and
rescheduling. This is the successor to the [closed-entry checkpoint](../closed-entry-108c135e8/).
All seven [watched-delete tests](watched-delete-green.log) pass with the
ordering correction, including both failed CI regressions. The rebuilt
server also passes the [workspace diagnostic replay](workspace-proof-green.log)
that changes the watched library and adds or removes incoming drivers.
The first watcher build reported an obsolete `BTreeMap` import left over
from the removed source query. The published follow-up `25a0af5af` removes
that import and keeps the same executable behavior.
