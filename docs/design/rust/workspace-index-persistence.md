# Workspace index persistence

The native language server stores disk-derived workspace index facts across
restarts when `workspaceScan.persistIndex` is enabled. The issue records
the storage and layout benchmarks. [Issue #2559](https://github.com/bitwisecook/tcl-lsp/issues/2559)

## Database ownership

Each executable build gets a directory under the user cache's `index`
directory. Its identity hashes the running executable with XXH3-128. The
workspace database key hashes the sorted root URIs. A library database key
hashes a sorted manifest of relative source paths and raw content hashes.

The Rust branch stores its own schema in redb using multi-writer transactions.
`serde-reflection` describes the stored types and provides their schema
fingerprint. The schema uses postcard for records and LZ4 for content-addressed
fact blobs. Source positions in a chunk are relative to that chunk. The
file's placement list preserves the original fact ordering. Rows that span
several commands or have no position use a file-level chunk. The names index
links qualified declarations to the files holding their facts.

`tcl index --drop` clears owned facts and increments the database's drop
epoch in a single transaction. A write built against an earlier epoch
cannot refill the cache. The database file stays openable by existing
processes. `tcl index gc` sweeps unreachable blobs and compacts when redb
can acquire the necessary lock.

The native `tcl-lsp.dropIndexes` command uses the same cache discovery and
drop transactions as the CLI. It serialises with workspace scans and stops
the active workspace cache's pending writes. Queries continue to use the
in-memory index. The result reports the number of cleared databases and any
failures are recorded in the server log.

## Workspace restore

The server discovers packages and enumerates candidates through its source
store. It hashes raw source bytes and validates settings, dialect, pack
identity, the initial package resolver's inputs, and recorded sidecar reads
and misses. It decodes the validated seed into plain index rows. The existing
disk-publication transaction installs the facts, publishes Salsa source
inputs and preserves authoritative open buffers. Watched-file and close
publications read disk after any scan already in progress. A watched package
registry or closed script that adds or removes a statically resolvable
`auto_path` contribution refreshes the package resolver.

A source-site namespace or class-factory oracle has its own view key. The
cross-file passes still establish which views the current workspace needs.
A view enters persistence only when the source snapshot matches disk. The
initial scan commits after these passes. Saves, watched file changes and
closed documents queue a disk-only refresh after a 60-second quiet period.
Orderly shutdown gives pending writes and open documents' backing files one
second to flush. A timeout or abrupt exit leaves a committed snapshot for the
next startup to validate against disk. The server opens a replacement database
if redb cannot recover a damaged one, and re-encodes invalid rows or blobs on
a cache miss. A cache open timeout falls back to source analysis.

`tcl-lsp.rebuildWorkspaceIndex` stages the closed-file scan with workspace and
view restoration disabled. The live publication installs the new facts, Salsa
inputs, and package resolver together. Cancellation during analysis leaves the
prior live generation available. The publication keeps current open buffers
and retires stale closed entries. On native hosts with persistence enabled,
one transaction advances the drop epoch and replaces the saved facts after the
derived views are ready. Shared library databases are opened on demand.

Workspace persistence is session-wide. An explicit project or scoped editor
opt-out vetoes persistence for a multi-root session. Each transition revokes
the prior configuration's write permission, including work that started
before a database handle was installed.

## Library restore

The on-demand package and autoload paths select implementation files before
consulting the cache. Known Tcl releases filter guarded registrations before
version selection. An exact version requirement carries through statically
ordered `source` calls. References and rename use the package
selection at each call site. Rename declines a shared call site when its
source paths can load different releases of that command.

External libraries use standalone analysis with the current registry and
dialect. Their keys include analysis inputs and the nearest readable
sidecar's content. An on-demand worker checks the resolver generation and
affected index rows before publishing. A navigation request rechecks the
source of an attached library file and uses its matching bytes to translate
spans. Several projects can reuse the same library facts. When a manifest changes, the server can seed matching files
from the newest saved database for that library family. Vendored files stay
in the workspace layer.

## Inspection

The startup log reports hits, analyses and rejection reasons.
`tcl-lsp.indexStatus` reports the last scan and cache database status.
The MCP tool `index_status` reports the saved databases. `tcl index dump
--canonical` emits decoded facts in stable file order.
`TCL_LSP_INDEX_VERIFY=sample` or `all` compares restored workspace rows
with fresh facts and invalidates the cache on a mismatch.
