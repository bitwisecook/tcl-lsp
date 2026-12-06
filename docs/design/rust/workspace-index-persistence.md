# Workspace index persistence

The native language server stores disk-derived workspace index facts across
restarts when `workspaceScan.persistIndex` is enabled. The issue records
the storage and layout benchmarks. [Issue #2559](https://github.com/bitwisecook/tcl-lsp/issues/2559)

## Database ownership

Each executable build gets a directory under the user cache's `index`
directory. Its identity hashes the running executable with XXH3-128. The
workspace database key hashes the sorted root URIs. A library database key
identifies an installation by its canonical directory. Projects that use the
same installation share its database. Relative source paths identify rows.
Database filenames put a readable source name before the identity hash.

The Rust branch stores its own schema in redb using multi-writer transactions.
`serde-reflection` describes the stored types and provides their schema
fingerprint. The schema uses postcard for records and LZ4 for content-addressed
fact blobs. File rows and fact blobs carry checksums. Source positions in a chunk are relative to that chunk. The
file's placement list preserves the original fact ordering. Rows that span
several commands or have no position use a file-level chunk. The names index
links qualified declarations to the files holding their facts.

Each new database stores the server's version, Git revision, compiler, build
target and profile, executable identity and runtime platform. This provenance
record has a 64-bit magic value, a version and an XXH3 checksum. The schema
fingerprint and exact executable identify compatible caches. Platform details
are informational.
Source metadata identifies the workspace roots, library directory and
declared package versions, or SpecTcl file and vocabulary version.

The database header carries a 64-bit magic value and an increasing integer
format version. Bump that version when a persisted table or row encoding
changes. Compiled artifact families also declare their own increasing integer
format version. A family version identifies the payload schema independently
of the redb format and participates in the database path.

`tcl index --drop` clears owned facts and increments the database's drop
epoch in a single transaction. A write built against an earlier epoch
cannot refill the cache. The database file stays openable by existing
processes. `tcl index gc` sweeps unreachable blobs and compacts when redb
can acquire the necessary lock.

The native `tcl-lsp.dropIndexes` command uses the same cache discovery and
drop transactions as the CLI. It serialises with the background writer and
revokes writes queued before the clear. Queries continue to use the
in-memory index. Later changes can be saved using the new epoch. The result
reports the number of cleared databases and records failures in the server log.

## Workspace restore

The server discovers packages and enumerates candidates through its source
store. It hashes raw source bytes and validates the file's analyser settings,
dialect, pack identity, and recorded sidecar reads and misses. A separate
snapshot retains the resolved packages and candidate files. Its proofs cover
the current search paths, directory listings, loader bytes, and missing paths.
Changing discovery inputs rebuilds that snapshot while unchanged file rows
remain reusable. The server decodes the validated seed into plain index rows.
The disk-publication transaction installs the facts, publishes Salsa source
inputs and preserves authoritative open buffers. Watched-file and close
publications use the same analysis and sidecar resolution as the cold scan.
Watched sidecar changes refresh affected closed files. A watched package
registry or closed script that adds or removes a statically resolvable
`auto_path` contribution refreshes the package resolver.

A source-site namespace or class-factory oracle has its own view key. The
cross-file passes still establish which views the current workspace needs.
A view enters persistence only when its source snapshot matches disk.
Interactive rehoming updates the live view and offers it to the idle
writer for disk validation. The startup scan prunes retired view keys.
Compiler item trees, per-file call-site contributions, and eligible compiler
findings carry their own text and semantic fingerprints. A finding from an
unsaved buffer is saved only if the corresponding text reaches disk by the
time the writer validates it.

The idle writer can also save a reopened tab's complete diagnostic report and
the index records published with it. The report uses the editor's exact
source text and diagnostic settings. Its proof covers admitted project
sources and dialects, command resolution and call-site evidence, the
selected package loaders, nearest sidecar files, and the external reads
made while refining the report. An unchanged tab can restore the full
diagnostic set and its records in one publication. The server verifies the
report against the current workspace, applies the editor's current document
version, and uses the same publication for push and pull clients.
The server prepares new proofs for opened disk text and saved revisions.
The idle writer verifies that the editor's saved bytes reached disk.

The standalone records needed at `didOpen` have their own snapshot. They are
available before the full diagnostic report and use the same source, dialect,
pack, settings and class-factory inputs as a fresh open. A document with a
sidecar continues through its ordinary standalone analyser.

Changed or unverified inputs take the normal diagnostic path. This includes
incomplete scripts using the recovery analyser and sessions that dispatch an
executable SpecTcl hook. A hook's answer may depend on process-local evaluator
state. The startup wait is bounded and applies only when there is a saved
candidate for the opened bytes. Closing the editor before the idle writer
has saved the report leaves the next session free to recompute it.

`tcl-lsp.rebuildWorkspaceIndex` stages the closed-file scan with workspace and
view restoration disabled. The live publication installs the new facts, Salsa
inputs, and package resolver together. Cancellation during analysis leaves the
prior live generation available. The publication keeps current open buffers
and retires stale closed entries. Navigation uses the live index while a
rebuild runs. On native hosts with persistence enabled, the idle writer
advances the drop epoch and refills the saved facts in batches. If the server
exits mid-refill, the next start analyses the missing files.

Workspace persistence is session-wide. An explicit project or scoped editor
opt-out vetoes persistence for a multi-root session. Each transition revokes
the prior configuration's write permission, including work that started
before a database handle was installed.

## Idle writes

The server publishes live index results before writing them to disk. A single
background worker coalesces pending rows by database and file. It opens or
repairs writable databases, encodes facts, and commits batches after one second
with no foreground request or workspace scan. After twenty seconds of pending
work it can use smaller batches between requests, so frequent autosaves can
still make progress. Contended writes are retried with backoff. A changed
drop epoch fences older work while later updates use the current epoch.
Rows over the configured in-memory limit retain their source identifiers and
are reanalysed in later idle batches.

Orderly shutdown gives already-analysed facts a short, bounded chance to
commit. Saved-file updates that still require analysis wait until the next
start. After a timeout, crash, or partial write, the next startup validates
committed rows against disk and analyses missing or invalid facts. If redb
cannot recover a damaged database, the writer opens a replacement.

During idle maintenance, the server applies the configured retention budgets
and sweeps unreferenced blobs in large databases. By default it keeps the
current and two other builds, 64 workspace databases up to 512 MiB, 32
library databases up to 256 MiB, and 256
compiled artifact databases up to 256 MiB. Active or unverified databases are
skipped. Redb can compact when it can acquire the necessary lock.
The retention score estimates the work a cache can save. It multiplies
observed rebuild time by recent reuse and divides by the square root of the
database size. Reuse halves after one day for workspace and library caches
and after two days for compiled artifacts. Idle reads record reuse explicitly
on filesystems that suppress access times. Older databases without measurements
start with a size-based estimate. The current database takes priority within
its budget, and a database another process holds can temporarily exceed it.
The session reads these budgets and the pending-row limit from
`workspaceScan.cacheLimits` in its merged user, editor, and primary project
configuration.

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
affected index rows before publishing. Navigation to an attached library
uses its indexed source text and line offsets while its file metadata still
matches. A changed file is revalidated before the server uses its spans.
Library lookups open existing caches read-only and queue new facts for the
idle writer. Editing an installation updates its rows in the same database.
Vendored files stay in the workspace layer.

`tcl index build` runs the selected server executable with an explicit directory
list. It uses the library reader's source, dialect and dependency validation and
writes transactional batches. The command keeps facts for files outside the
requested paths, so prebuilding a subdirectory does not erase the rest of the
installation's saved facts. Once an installation can be reached, an idle
maintenance pass removes entries for sources confirmed absent from disk.

## Compiled artifacts

The shared store puts each SpecTcl file in its own redb database under
`artifacts/`.
An artifact family owns its input fingerprint and typed payload. The shared
store supplies build isolation, per-record checksums, transactions, bounded
retention, inspection and drop epochs. The idle writer encodes and writes
artifacts after the foreground quiet period. A cache miss or unreadable
record falls back to the artifact family's ordinary build.

SpecTcl stores its evaluated registrations and their original source positions.
The key includes pack contents, the vocabulary and loader versions, the
provenance tier, and workspace trust. Restoring a pack skips segmentation and
evaluation, then constructs live command specs and binds hooks from the saved
registrations. Packs with external includes or target-dependent registrations
take the normal loader path. Package backings are resolved against current
inputs. Editor rebuilds re-evaluate the current packs and queue the refreshed
artifacts.

The executable rows retain compiled instructions, constants, and symbolic
bindings. The VM admits them against its runtime profile and binds each
sandbox's live commands when it builds a worker. Executable rows are
authenticated with a private local key before decoding. The `tclvm`
`--persist-warmup` option uses the same store for the embedded autoload
bootstrap, with fresh interpreter and host state on every run.

## Inspection

The startup log reports hits, analyses and rejection reasons.
`tcl-lsp.indexStatus` reports the last scan and cache database status.
The MCP tool `index_status` reports the saved databases. `tcl index dump
--canonical` emits decoded facts in stable file order.
`tcl index info` reads producer provenance without decoding file rows.
`tcl index dump --table artifacts` lists artifact keys and encoded lengths.
`tcl index verify` validates the database header and every saved artifact.
`TCL_LSP_INDEX_VERIFY=sample` or `all` compares restored workspace rows
with fresh facts and queues a replacement row on a mismatch.


## Inspection and maintenance

The terminal and browser explorers and the CLI's `record` and `validate`
commands use the same paged index inspection operations. Each request opens
its own read transaction. The shared inspection layer attaches relationships
using the originating field, the destination database and exact stored row
key, and the destination field. Both explorers use JSON Pointers for
nested fields. The browser stores the pointer in the fragment, and the
terminal expands and selects the corresponding tree row. File references
resolve against saved keys and the library installation recorded in
provenance. A scoped explorer resolves links within its selected database.
When a file's fingerprint incorporates per-file inputs, its link to the
workspace inputs is separate from the fingerprint field. Bytecode inspection
checks the executable envelope and uses the compiler explorer's disassembly
serializer and browser renderer. The VM's embedded autoloader source is
supplied by the same runtime function that produces it at startup.

The database panel uses the score calculated by idle maintenance. File and
context rows inherit database retention. Shared startup artifacts are kept
during per-database trimming. Other artifacts are bounded by count and bytes
and trimmed in write order. The explorer shows the stored order and budget
alongside database retention.

Clear establishes a new cache-wide generation while holding an exclusive
filesystem lock. Publishers hold the shared lock while committing and check
the generation captured before computing the work. Targeted removal checks
both the database epoch and the selected row digest. It updates row and
secondary-index data in one redb transaction. The browser server binds to
IPv4 loopback, checks the exact Host and Origin, and accepts operations through
a bounded JSON API. It requires no sign-in or token.
