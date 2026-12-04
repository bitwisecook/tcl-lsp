# Workspace index persistence

The server keeps the workspace index in a per-workspace redb database, so a
restart re-analyses only the files that changed, and an unchanged checkout
re-analyses none of them (issue #2559). This page records the design the owner
chose on 4 December 2026 for both the `work` and `rust` branches. The two
implementations share libraries, schema shape and strategy, not an on-disk
format. Nothing here is implemented yet. Read it before changing what the
startup scan publishes, what an analysis reads from disk, or anything that
could make a restored index answer differently from a cold scan.

## The guarantee

A restored index is the index a cold scan of the same inputs would publish.
Persistence is an optimisation of the startup scan, never a second source of
truth. Every query answers the same way whether its rows came from the
database or from a cold scan. Every way the database can fail (missing,
locked, corrupt, from another build, from another schema) ends in a cold
scan and a logged reason, never in an error or a partial index.

## Choices

| Concern | Choice | Not chosen, and why |
|---|---|---|
| Storage engine | [`redb`](https://crates.io/crates/redb) 5: pure Rust, ACID write transactions, MVCC readers, crash-safe commits, typed tables, a pluggable `StorageBackend` | SQLite (C, no `wasm32-unknown-unknown`); LMDB via `heed` (C, and `EnvOpenOptions::open` is `unsafe`, which `unsafe_code = "forbid"` rules out); a hand-written snapshot file (our own structures and parser, no transactions or locking); `fjall`, `sled` (heavier engine, or an unstable on-disk format); `native_db` (a model-migration layer we do not need, because derived data is dropped, not migrated) |
| Value encoding | `serde` + [`postcard`](https://crates.io/crates/postcard) 1 on the persistence schema's own types | `serde` on internal types, or salsa's `persistence` feature: both tie the database to implementation detail |
| Compression | [`lz4_flex`](https://crates.io/crates/lz4_flex) 0.14 block format, one value at a time, features `std`, `safe-encode`, `safe-decode`, `checked-decode` | zstd (C); `flate2`/`miniz_oxide` (slower for no need) |
| Content hash | xxh3-128 (`xxhash-rust`, already a workspace dependency) over the raw bytes the store returns | BLAKE3, SHA-2: collision resistance against a hostile repository is not worth the dependency |
| Cross-process locking | redb `ConcurrencyMode::MultiWriter`: two servers on one checkout both read and write; write transactions serialise across processes | `ExclusiveWriter`, redb's default, which would leave a second editor on the same checkout without the database |
| Location | `tcl_userdirs::cache_dir()/index/<xxh3-128 of the sorted, canonical root URIs>.redb`, one database per set of workspace roots | one shared database (every server would contend on one file) |
| A non-file input changed | full cold scan | partial invalidation, until a measurement shows it is worth the risk |

All four libraries are pure Rust, allowed by `deny.toml`, and build for native,
`wasm32-wasip1`/`wasip2` and `wasm32-unknown-unknown`.

### Fit check

A probe wrote and read synthetic per-document rows: 60 procs and 600 calls per
document, about 11.6 KiB of postcard. It encoded them with postcard and lz4_flex
and wrote them in one redb write transaction (release build, one core):

| Documents | Host | Stored | Write + commit | Read + decode |
|---|---|---|---|---|
| 322 | native, file backend | 4.1 MiB | 49 ms | 19 ms |
| 322 | `wasm32-wasip1` under Node's WASI, file backend | 4.1 MiB | 88 ms | 24 ms |
| 2000 | native, file backend | 17 MiB | 284 ms | 109 ms |

lz4 halved the encoded size. Two processes each ran 500 read-modify-write
transactions on one file in `MultiWriter` mode and lost no update. The
`wasm32-unknown-unknown` build compiled against `InMemoryBackend` but was not
run in a browser. Real index rows will differ in size and ratio; the canonical
dump below measures them.

## The database holds a schema, not a memory image

The tables, and every type stored in them, belong to a persistence schema
module with its own types. Conversion to and from the index's internal types
is explicit code in that module. A schema type never embeds an internal type,
so refactoring the analyser does not change the format, and `tcl index` can
read a database without running the compiler.

| Table | Key | Value |
|---|---|---|
| `meta` | name | schema version, writer version, build identity, the global-inputs record, workspace roots, last write time |
| `files` | document URI | content hash, byte length, dialect, the views analysed, the probe log, and the build identity and global-inputs hash the facts were computed under |
| `facts` | (document URI, view) | lz4(postcard(`DocumentFacts`)) |
| `workspace` | name | workspace-derived values the startup passes compare against, such as the class-factory oracle fingerprint |

`DocumentFacts` holds the rows the index keeps per document: procs, classes and
their member spans, variables, qualified variable references and aliases,
namespace references, invocations with their enclosing bodies, `source` edges
and path-constant writes, package requires, provides, `ifneeded` and prefer
rows, command links, glob imports, exports, forgets, deletions and
retirements, defined symbols, and the document's `auto_path` contributions.
The view is the standalone analysis or a source-site namespace from source
rehoming.

Two version words, with different jobs:

- **Schema version**, in `meta`: changes only when the facts schema changes.
  On a mismatch the server drops the tables in one write transaction and runs
  a cold scan. Derived data is never migrated. A tool may still read a schema
  version it knows, in order to report on it.
- **Build identity**: xxh3-128 of the running server executable, cached in
  memory by its path, length and mtime. A WASM host uses an identity embedded
  at build time. Facts depend on analyser semantics, so a different build
  invalidates them, but the format stays readable. A hand-bumped constant is
  not used: on `work` the analyser changes with every commit.

## The validity key

The key is what the analysis actually read, not a hand-kept list of inputs.

| Input | Examples | Fingerprint | On a change |
|---|---|---|---|
| Build | the server binary | build identity | cold scan |
| Settings | editor settings, `.tcl-lsp.ini`, default, folder and document dialects, `[workspaceScan] max_files`, script encoding | canonical record of the *resolved* values (everything `FreshAnalyserInputs` holds, plus the dialect selections and the scan budget) | cold scan |
| Registry | bundled, user and workspace packs, `tclLsp.specPacks`, `-package-source` files, the deferred-pack set | `pack_key` plus a 128-bit registry identity computed by `tcl-registry` from its snapshot key | cold scan |
| Package world | library paths, `TCLLIBPATH` and `TCL_LIBRARY` resolution, discovered installations, `pkgIndex.tcl` and `tclIndex` contents | xxh3-128 of the canonical pre-scan package database, each index file's content hash included | cold scan |
| The file itself | its bytes, path and dialect | xxh3-128 of the raw bytes, path, dialect | replay that file |
| What its analysis probed | sidecar `<dialect>.tcl.stubs` looked up in every ancestor directory, found or not; anything else read through the store | the probe log: path → absent, or path → xxh3-128 | replay that file |
| Workspace-derived | class-factory oracle, source-site namespaces, imported constants, declared surface | fingerprint in `workspace` or in the view key | the existing fixpoint passes re-index what they affect |

The global-inputs record is stored whole, not only its hash, so `tcl index
explain` can say which setting, pack or library changed.

**Recorded reads.** Workspace-indexing rule 7 already routes the scan's file
access through `SourceStore`. A recording wrapper over it captures every read
and every miss made while analysing one file. Two reads bypass the store
today and must move behind it before persistence ships, or a new nearer stubs
file or a tcllib upgrade would leave stale facts:

- sidecar stubs: `std::fs::read_to_string` in `scan_sidecar_stubs`
  (`rust/tcl-compiler/src/analyser/utils/stub_directives.rs`), which walks up to
  the filesystem root;
- Tcl installation discovery: `std::fs::read_dir` and environment reads in
  `rust/tcl-ide-workspace/src/tcl_install.rs`.

A `make rust-check` gate then forbids `std::fs` in the analysis crates.

**Hashing on load.** Every candidate file is read and hashed, in parallel on
the blocking pool. Reading is cheap next to analysis, and the bytes are needed
anyway for the salsa source inputs. A `stat`-only fast path is not part of the
design. If it is added after measurement, it compares length, nanosecond
mtime, ctime and inode, and hashes any file whose mtime falls within two
seconds of the last write.

## Restore and replay

1. Open the database in `MultiWriter` mode. If it cannot be opened (missing,
   corrupt, a redb lock-protocol mismatch with another process), record the
   reason and run a cold scan. A corrupt or incompatible file is recreated once
   no other process holds it.
2. In one read transaction, so every row comes from one consistent commit, read
   `meta` and compare the schema version, build identity and global-inputs
   record with the ones this process resolved. On any difference, cold scan.
3. Enumerate candidate files as the scan does today
   (`collect_tcl_files`). Read and hash each file, and re-probe its probe log.
4. Install the facts of every file whose hash and probes match, through the same
   publication gates, epochs and generations a scan batch uses. Feed their
   bytes to the salsa source inputs, and their `auto_path` rows to the package
   resolver.
5. Replay changed, added and corrupt entries through the closed-file reindex
   path (`batch_reindex_from_disk_using`). Remove deleted files.
6. Run the cross-file passes as today: source rehoming, class-factory sync,
   factory-consumer reindex, subclass methods. On an unchanged restore each must
   find nothing to do. The acceptance test counts per-file analyses, and the
   count is zero.
7. Publish the source-inventory receipt as complete only if every candidate was
   either validated or analysed.

## Writing

- One write transaction per write, with redb's default immediate durability.
  It writes every changed `files` and `facts` row, the deletions, and `meta`.
  A reader never sees half a scan.
- The server writes after the startup scan publishes (if anything was
  analysed), then after 60 seconds of index quiescence when the index
  generation has moved since the last write. It never writes on a request path,
  and it does not depend on shutdown, since an editor may kill the process.
- Rows are computed only from bytes read through the store, never from an
  editor buffer: an open document's row stays the last disk-derived one.
- A write first re-reads `meta`. If another process committed a different
  build or global-inputs record, the write replaces it, and both processes
  stay correct because each validates on load.
- Databases unused for 30 days are deleted, and the directory is capped at
  1 GiB, oldest first. Compaction is explicit (`tcl index gc`), plus an
  opportunistic start-up step when no other process holds the file.

## Branch notes

Same libraries, schema shape and strategy on both branches; neither reads the
other's database.

- **`rust`**: `DocumentRecords` already holds plain rows, so `DocumentFacts`
  maps onto it almost field for field, and a restore installs records
  directly. The module sits beside the workspace index in `tcl-lsp-core`; the
  server glue goes in `tcl-lsp-server`.
- **`work`**: under the one-database rule
  ([caching design](../../work/name-handling/caching-design.md#one-architected-layer)),
  the module lives in the database crate (`tcl-lsp-db`, to become `tcl-db`),
  and the global-inputs record is read off its versioned inputs once the
  registry, packs and profiles are database inputs. The index keeps the actual
  producer (`Arc<AnalysisResult>`) behind each source view. A restored document
  therefore needs a new state: its facts answer fact queries, and an operation
  that needs the producer re-analyses the document's current, already-validated
  bytes. That is a fresh actual analysis, not an owner rebuilt from a label.
  The startup passes in step 6 must run from facts, or the facts schema grows
  the field they need.

## Visibility

- **Log:** one start-up line, for example `index: restored 318/322, re-analysed 4
  (2 changed, 1 added, 1 stub probe changed), 41 ms`.
- **Rejection reasons** are typed: `SchemaChanged`, `BuildChanged`,
  `GlobalInputChanged { which }`, `ContentChanged`, `Added`, `Deleted`,
  `ProbeChanged { path }`, `EntryCorrupt`, `DatabaseUnavailable { cause }`,
  `VerifyMismatch`.
- **CLI:** `tcl index status | explain <file> | verify | dump --canonical |
  clear | gc`. `dump --canonical` also serves as the test oracle.
- **LSP and MCP:** an LSP command, `tcl-lsp.indexStatus`, and an MCP tool,
  `index_status`, report the database path, schema and build, row and byte
  counts, the last restore's counts and reasons, and verification results.
- **Controls:** the setting `tclLsp.workspaceScan.persistIndex` (INI
  `[workspaceScan] persist_index`) is off for one release, then on. The
  environment variables `TCL_LSP_INDEX_CACHE_DISABLE`,
  `TCL_LSP_INDEX_CACHE_DIR` and `TCL_LSP_INDEX_VERIFY` (`off`, `sample` or
  `all`) mirror the SpecTcl cache's.

## Decision rules

1. Delete the database and nothing breaks but start-up time. No database
   condition is surfaced to the user as an error.
2. A schema type never contains an internal type. Conversion is explicit code
   in the persistence module.
3. A file read made while analysing a document goes through `SourceStore`, so
   the probe log sees it. An input outside the store belongs in the
   global-inputs record.
4. A change to a global input runs a cold scan. A changed file or probe
   replays that file. There is no other invalidation path.
5. Restored facts are installed through the same publication gates as a scan
   batch. A restore never certifies coverage that it did not validate.
6. Facts are computed from store bytes, never from editor buffers.
7. A schema change bumps the schema version. Derived data is never migrated.
8. Cold scan and restore-plus-replay produce byte-identical canonical dumps.

## Delivery

The order, tracked on issue #2559:

1. Measure each `workspace_scan_trace!` stage, and CPU time to idle across two
   starts, on a 300-file Tcl/Tk application and on tcllib.
2. Move the two store bypasses behind `SourceStore`, and add the `std::fs`
   gate.
3. Add the recording `SourceStore` wrapper and the per-analysis probe log.
4. Add the facts schema and `tcl index dump --canonical`, with a determinism
   test (two cold scans dump identically).
5. Add the redb database: restore and replay, writing, settings and
   environment variables, `tcl-lsp.indexStatus`, the `tcl index` verbs and the
   MCP tool.
6. Tests:
   - the differential test (cold scan versus restore plus replay) over fixed
     edit scripts in CI, plus a generator-driven variant that is `#[ignore]`d
     into `make test-exhaustive`;
   - corrupt, locked and foreign-build database tests;
   - the issue #2559 end-to-end test: on a second start, zero per-file
     analyses and lower CPU time to idle, and cross-file definition still
     finds a procedure that moved between sessions.
7. Sampled verification in idle time: a mismatch drops the database and logs
   `VerifyMismatch`. Then turn the setting on by default.

## File-path anchors

- `rust/tcl-ide-workspace/src/workspace_index.rs` — the index the facts restore
  into.
- `rust/tcl-ide-workspace/src/workspace_index/source_views.rs` — the retained
  producers a restored `work` document lacks until it is re-analysed.
- `rust/tcl-lsp-server/src/workspace/folder_scan.rs` — `scan_workspace_folders`,
  the cold scan restore must match.
- `rust/tcl-lsp-server/src/workspace/scan_batches.rs` — per-file analysis and
  batch publication.
- `rust/tcl-lsp-server/src/workspace/disk_reindex.rs` — the replay path.
- `rust/tcl-lsp-server/src/workspace/class_factories.rs`,
  `rust/tcl-lsp-server/src/workspace/source_rehoming.rs` — the cross-file passes
  that must be no-ops on an unchanged restore.
- `rust/tcl-lsp-session/src/fresh_analysis_cache.rs` — `FreshAnalyserInputs`,
  the in-process inputs the settings fingerprint reproduces.
- `rust/tcl-source-store/src/vfs.rs` — `SourceStore`, which the recording
  wrapper wraps.
- `rust/tcl-compiler/src/analyser/utils/stub_directives.rs`,
  `rust/tcl-ide-workspace/src/tcl_install.rs` — the two reads that bypass the store.
- `rust/tcl-spectcl/src/cache.rs` — the existing disposable cache whose
  conventions (xxh3 keys, environment switches, fall back and never fail) this
  follows.
- `rust/tcl-userdirs/src/lib.rs` — `cache_dir()`.

## Failure modes

- An analysis reads a file outside `SourceStore`: an edit to it never
  invalidates, and the restored facts go stale silently.
- An input is folded into an in-process epoch but not into the global-inputs
  record: a settings or pack change survives a restart.
- A schema type embeds an internal type: every analyser refactor changes the
  format, and tools must link the compiler to read the database.
- A restore publishes outside the scan's publication gates, or certifies
  inventory coverage it did not validate: rename's absence proofs become
  wrong.
- Facts are taken from an open buffer: unsaved edits leak into the next
  session's index.
- A start-up pass re-analyses on an unchanged restore: correct, but the
  restart saves nothing.

## Discoverability

- [Design doc index](../README.md)
- [workspace-indexing.md](../contracts/workspace-indexing.md) — what the index
  holds and how a live session keeps it current; this page covers carrying it
  across processes.
- [lsp-source-store.md](../contracts/lsp-source-store.md) — the store every
  recorded read goes through.
- [spec-packs.md](../registry/spec-packs.md) — the compiled-pack cache and the
  pack-set key.
- [lsp-performance.md](lsp-performance.md) — how to measure the start-up cost
  this removes.
