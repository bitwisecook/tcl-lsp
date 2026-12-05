# Workspace index persistence

The server keeps the facts its workspace index is built from in redb
databases, so a restart re-analyses only what changed (issue #2559). There is
one database per library, shared by every workspace on the machine, and one
database per workspace. An unchanged checkout re-analyses nothing, and a
tcllib analysed for one project is not analysed again for the next one that
uses the same dialect and settings. The owner chose
this design on 4 and 5 December 2026 for both the `work` and `rust` branches.
The two implementations share libraries, schema shape and strategy, not an
on-disk format. Nothing here is implemented yet. Read it before changing what
the start-up scan publishes, what an analysis reads from disk, how library
files are indexed, or anything that could make a restored index answer
differently from a cold scan.

## The guarantee

A restored index is the index a cold scan of the same inputs would publish.
Persistence is an optimisation of the start-up scan and of on-demand library
indexing, never a second source of truth. Every query answers the same way
whether its rows came from a database or from analysis. Every way a database
can fail (missing, locked, corrupt, from another build, from another schema)
ends in analysis and a logged reason, never in an error or a partial index.

## Choices

| Concern | Choice | Not chosen, and why |
|---|---|---|
| Storage engine | [`redb`](https://crates.io/crates/redb) 5: pure Rust, ACID write transactions, MVCC readers, crash-safe commits, typed tables, a pluggable `StorageBackend` | SQLite (C, no `wasm32-unknown-unknown`); LMDB via `heed` (C, and `EnvOpenOptions::open` is `unsafe`, which `unsafe_code = "forbid"` rules out); a hand-written snapshot file (our own structures and parser, no transactions or locking); `fjall`, `sled` (heavier engine, or an unstable on-disk format); `native_db` (a model-migration layer we do not need, because derived data is dropped, not migrated) |
| Stores | one database per library, shared machine-wide, and one per set of workspace roots, all under `tcl_userdirs::cache_dir()/index/<server version>-<build>/` | one database per workspace only (every project stores, and analyses, its libraries again); one database for everything (every server contends on one file, and one library cannot be rebuilt or dropped alone) |
| Layout | content-addressed chunk facts: each top-level command's facts stored once under the hash of their encoding, positions relative to the command, a per-file chunk list, and a name index | one compressed record per file (smallest, but no lookup by name, and nothing shared between dialects or versions); one row per fact (4× larger, 2–5× slower to write, over 100 ms to rewrite one tcllib file) |
| Value encoding | `serde` + [`postcard`](https://crates.io/crates/postcard) 1 on the persistence schema's own types | `serde` on internal types, or salsa's `persistence` feature: both tie the database to implementation detail |
| Schema description | a [`serde-reflection`](https://crates.io/crates/serde-reflection) 0.7 registry of every stored type, kept in the database; the schema fingerprint is xxh3-128 of that registry | a hand-bumped version constant: a missed bump decodes the old bytes as the new type |
| Compression | [`lz4_flex`](https://crates.io/crates/lz4_flex) 0.14 block format on fact blobs only, features `std`, `safe-encode`, `safe-decode`, `checked-decode`; small rows stay plain | zstd (C); `flate2`/`miniz_oxide` (slower for no need) |
| Content hash | xxh3-128 (`xxhash-rust`, already a workspace dependency) over the raw bytes the store returns | BLAKE3, SHA-2: collision resistance against a hostile repository is not worth the dependency |
| Cross-process locking | redb `ConcurrencyMode::MultiWriter`: servers on one checkout, or sharing one library, all read and write; write transactions serialise across processes | `ExclusiveWriter`, redb's default, which would leave a second server without the database |
| Library index source | built on first use on each machine, then shared | prebuilt indexes shipped with the server ([Prebuilt indexes](#prebuilt-indexes)) |
| A non-file input changed | the affected layer is analysed again | partial invalidation, until a measurement shows it is worth the risk |

All five libraries are pure Rust under licences `deny.toml` allows, and build
for native, `wasm32-wasip1`/`wasip2` and `wasm32-unknown-unknown`. A probe
wrote synthetic rows for 322 documents in 49 ms natively and 88 ms as
`wasm32-wasip1` under Node's WASI, and read them back in 19 ms and 24 ms;
`wasm32-unknown-unknown` compiled against `InMemoryBackend` but was not run in
a browser. Two processes each ran 500 read-modify-write transactions on
one file in `MultiWriter` mode and lost no update.

## Layers

### The library layer

A **library** is a package root outside the workspace roots that the package
resolver found: a directory on `auto_path`, `TCLLIBPATH`, an editor library
path or a discovered installation, or one directory below one (as Tcl's
`package unknown` scans), holding a `pkgIndex.tcl`; a Tcl module path root; or
a Tcl or Tk script library. Installed tcllib is one library, and so is Tk's
script library.

- **Identity** is the xxh3-128 of the library's manifest: every Tcl source
  and index file under its root, as (path relative to the root, content
  hash), sorted. A version string never identifies a library. A
  distribution-patched 8.6.14 and upstream 8.6.14 are two libraries; one
  tcllib installed at two paths is one.
- **Context.** Library files are analysed in library context: the library's
  own files, the registry and the dialect, and nothing from the workspace
  that required them. A context record names everything else the analysis
  may depend on: the dialect, the settings `FreshAnalyserInputs` carries, the
  registry identity, and the identities of any other libraries the analysis
  read from. Its
  xxh3-128 is the context id. One library database holds an analysis for
  every context any workspace on the machine has needed.
- **Closure.** A library analysis reads its own files and the registry. A
  read beyond them (a file outside the root, a resolver lookup into another
  library) is recorded in the probe log, and that library's identity enters
  the context. A fact that needs the consuming workspace, such as its
  declared commands, belongs to the workspace layer.
- **One behaviour on both paths.** Today `library_indexing.rs` analyses a
  library file inside the consuming workspace's context. That becomes library
  context on the cold path as well as the restore path, so the two still
  agree, and the differential test covers it.

### The workspace layer

The workspace database holds:

- the workspace's own files, everything under its roots, vendored copies of
  libraries included, analysed as today;
- everything that crosses into a library: a library file `source`d into a
  workspace namespace (a rehomed view), class factories and subclasses that
  span the boundary, and the cross-file passes' results;
- the libraries it used at its last write, by root, identity and context, for
  status and to open them early.

A vendored library stays in the workspace layer: vendored code is often
edited, and a content identity would mint a new library database on every
save.

### Loading on `package require`

- At start-up the resolver still reads only index files (`pkgIndex.tcl`,
  `tclIndex`). A library database is opened when a `package require` resolves
  into the library's root, or when a query reaches one of its files: the
  on-demand paths in `library_indexing.rs` and
  `capture_and_publish_library_files`.
- Opening one hashes the library's manifest (5 ms for tcllib's 1,303 files
  with a warm cache), opens its database, finds the context, and installs the
  facts of the files the requirement reaches (`packages` maps a package to its
  files), not the whole library.
- On a miss (no database, no rows for this context, a changed file) the server
  analyses those files as it does today, publishes them, and writes them to
  the library database in the background.
- Unconditional `package require`s found by the workspace scan open their
  libraries early, so cross-file features work before the first query.
- A binary extension loaded with `load` has no Tcl source. Spec packs describe
  it, and they have their own compiled cache (`rust/tcl-spectcl/src/cache.rs`).

### Versions and builds

- Two versions of a library are two identities and two databases. One
  workspace can attach both; the resolver picks the provider for each
  `package require` and `package prefer`, as it does today.
- A change inside a library gives it a new identity. Its new database starts
  from its predecessor's: every file whose content and context are unchanged
  copies its rows and blobs, and only the rest is analysed. The predecessor is
  the newest database in the directory with the same library name.
- Each server build has its own directory, so two builds on one machine (an
  editor's bundled server and a development build) never invalidate each
  other. `tcl index gc` removes builds unused for 30 days.

## Sharing

### Between dialects

The analyser was run over the same files under each dialect it supports and
the facts compared ([evidence](#dialects)):

| Library | Dialects | Files with identical facts | Identical fact rows |
|---|---|---|---|
| tcllib 2.0, 120-file sample | 9.0 or 9.1 against 8.6 | 119 of 120 | 100% |
| tcllib 2.0, the same sample | 8.5 against 8.6 | 106 of 120 | 94% |
| Tk 8.6.18 library | 9.0 against 8.6 | 115 of 115 | 100% |
| Tk 9.0.4 library | 9.1 against 9.0 | 123 of 123 | 100% |
| Scid | 9.0 against 8.6 | 106 of 109 | 99.3% |

The differences are real dialect behaviour, so dialects are never treated as
interchangeable.

- **Store once (this design).** A blob is keyed by the hash of its own
  encoding, so identical facts under several contexts are stored once. Two
  contexts of tcllib take 4.5 MiB against 4.0 MiB for one. Each context is
  still analysed.
- **Analyse once (later).** An analysis records the registry entries and the
  grammar and lexer features it consulted. Another context reuses the result
  when those reads resolve identically, which would cover 94–100% of files
  between 8.6, 9.0 and 9.1. It needs those reads instrumented and a
  cross-dialect differential test.

### Between versions

Whole files rarely survive a release; individual definitions survive far more
often ([evidence](#versions)):

| Library | Versions | Bytes shared, whole files | Bytes shared, definitions | New definition bytes in the latest step |
|---|---|---|---|---|
| Tcl script library | 8.4.20, 8.5.19, 8.6.14 (Ubuntu), 8.6.18, 9.0.4, 9.1.0 | 12% | 37% | 9.0.4 to 9.1.0: 18% |
| Tk script library | the same six | 19% | 49% | 9.0.4 to 9.1.0: 29% |
| tcllib | 1.21 (Ubuntu), 2.0 | 2% | 32% | 1.21 to 2.0: 50% |

Facts follow the text: every Tk chunk whose text was unchanged between 9.0.4
and 9.1.0 kept identical facts (3,075 of 3,075). With chunk blobs, adding the
next version to a database reuses 68–70% of fact bytes: tcllib 2.0 added 1.3
MiB to a tcllib 1.21 database, against 4.0 MiB on its own.

Library databases do not share storage across versions; a few MiB is not
worth coupling them. A new version copies whole files from its predecessor.
Reusing *analysis* per top-level command needs the analyser to reuse
per-command results within a file, and the key must then include what the
command depends on from earlier in the file (namespace path, imports,
aliases). That is later work, taken on only if measurement shows library
upgrades or edits pay for it.

## Prebuilt indexes

None ship. A shipped index helps only when the user's files match it byte for
byte. Against Ubuntu 24.04's packages, the oracle versions match little
([evidence](#prebuilt-index-match-rates)):

| Ubuntu 24.04 | Oracle | Files matching | Bytes matching |
|---|---|---|---|
| Tcl 8.6.14 script library | 8.6.18 | 3 of 19 | 1% |
| Tk 8.6.14 script library | 8.6.18 | 36 of 56 | 68% |
| tcllib 1.21 | 2.0 | 50 of 679 | 5% |

Building on first use covers every version and every patched copy, at the
cost of one analysis per library, context and build on each machine. Two
cases cannot be served that way and are separate work, because both need the
sources shipped and served as read-only documents: Tcl 9 keeps its script
library inside the executable's zip archive (`//zipfs:/app/tcl_library`), and
a library the user has not installed has no files at all. Shipped indexes
would use this format with an identity that does not depend on the platform
(server version and schema fingerprint), and CI would show the canonical
dumps agree on every platform.

## Database structure

### Principles

1. Each table holds one kind of thing: **identity** (what was read),
   **facts** (what was computed), or an **index** (how to find facts), plus
   `meta` and `schema`.
2. Keys are readable: relative paths, qualified names, package names.
   Hashes appear only as identities, stored as `u128` and printed in hex.
3. Facts are content-addressed blobs, written once and shared by every row
   that produces the same bytes.
4. Positions are relative to the chunk that holds them. Nothing in a blob
   depends on text outside its chunk: no first-occurrence lines, no file-wide
   counts. Values like those are derived after loading.
5. Small rows are plain postcard; only blobs are compressed.
6. The database describes itself: `schema` holds the registry of every stored
   type, and the schema fingerprint is derived from it.
7. The directory layout is readable without a tool.

### Files on disk

```text
<cache_dir>/index/
  2.3.0-9ad25e4f69cb/                    one directory per server build
    lib/
      tcllib-2.0-3f1c9a07e2b4.redb       one database per library identity
      tk-9.0.4-b81d0c52a9e6.redb
    ws/
      6e02f7c4d1a8.redb                  one database per set of workspace roots
```

The library file name carries the name and version the library's index files
declare, for people; only the identity suffix is used to find it.

### Tables

| Table | In | Key | Value | Kind |
|---|---|---|---|---|
| `meta` | both | name | `kind` (library or workspace), schema fingerprint, build identity, server version, creation and last-use times; for a library, its name, provided packages and manifest identity; for a workspace, its roots | identity |
| `schema` | both | type name | that type's `serde-reflection` format | description |
| `contexts` | both | context id | the whole context record: dialect, analyser inputs, registry identity, required library identities | identity |
| `files` | both | path relative to the root | content hash, length, chunk list (start, length, namespace or class, source hash), probe log (path, absent or hash) | identity |
| `analyses` | both | (context id, path, view) | the file-level blob id, and one blob id per chunk, aligned with `files` | facts |
| `blobs` | both | blob id: xxh3-128 of the encoding | lz4(postcard(`ChunkFacts`)) | facts |
| `names` | both | (qualified name, kind, path, context id) | chunk index | index |
| `packages` | library | (package, version) | the files its `ifneeded` script loads | index |
| `libraries` | workspace | library root | identity, context id, name, version, last use | identity |
| `workspace` | workspace | name | workspace-derived fingerprints the start-up passes compare against, such as the class-factory oracle's | identity |

`ChunkFacts` holds the rows the index keeps, for one chunk: procs, classes and
their member spans, variables, qualified variable references and aliases,
namespace references, invocations with their enclosing bodies, `source` edges
and path-constant writes, package requires, provides, `ifneeded` and prefer
rows, command links, glob imports, exports, forgets, deletions and
retirements, defined symbols, and `auto_path` contributions. A **view** is the
standalone analysis, or a source-site namespace from source rehoming.

A **chunk** is one top-level command, found by the segmentation owner
(`group_commands` in `tcl-lexer`, `segment_commands` in `tcl-source`) with the
file's full `LexerConfig`. The literal braced bodies of `namespace eval`,
`oo::class create` and `oo::define` are split into their own commands, which
carry the namespace or class as their chunk context. A fact belongs to the
innermost chunk that holds its whole span; one that no chunk holds goes into
the file-level blob with absolute positions.

Two version words, with different jobs:

- **Schema fingerprint**, in `meta`: xxh3-128 of the canonical `schema`
  registry, computed from the types, so any change to a stored type changes
  it with no constant to bump. On a mismatch the server drops the tables in
  one write transaction and analyses. Derived data is never migrated.
- **Build identity**: xxh3-128 of the running server executable, cached in
  memory by its path, length and mtime; a WASM host uses an identity embedded
  at build time. It names the directory, so a different build uses different
  databases. A hand-bumped constant is not used: on `work` the analyser
  changes with every commit.

### Reading it

- **`tcl index`**: `status`; `libs`; `explain <file>`, which says why a file
  was or was not restored; `show <qualified name>`, which lists definitions
  from every attached database; `files`; `dump`; `schema`; `verify`; `clear`;
  `gc`.
- **`tcl index dump --table <name> --format jsonl`** writes any table as JSON
  lines, decoded through the stored `schema`, so it can be loaded into SQLite,
  DuckDB or `jq` with no C dependency in the server. `dump --canonical` is the
  differential test's oracle.
- The decoder reads postcard through the stored registry, not through
  compiled types, so a `tcl index` from any build can read a database written
  by another, at least for reporting.

### Performance

Real analyser output for tcllib 2.0 (794 files, 242,000 fact rows), written
by a release build on one core, median of five runs
([evidence](#database-layouts)):

| Layout | Contexts | Size | Write | Restore | 1,000 name lookups | Rewrite one file |
|---|---|---|---|---|---|---|
| file blobs and a name index | 1 | 3.5 MiB | 78 ms | 43 ms | 157 ms | 10 ms |
| one row per fact | 1 | 14.8 MiB | 378 ms | 113 ms | 3 ms | 146 ms |
| **chunk blobs and a name index** | 1 | 4.0 MiB | 158 ms | 97 ms | 22 ms | 13 ms |
| file blobs and a name index | 2 | 6.0 MiB | 85 ms | 47 ms | 127 ms | 8 ms |
| one row per fact | 2 | 29.1 MiB | 701 ms | 126 ms | 4 ms | 110 ms |
| **chunk blobs and a name index** | 2 | 4.5 MiB | 241 ms | 72 ms | 18 ms | 10 ms |

Chunk blobs cost 15% more space and 50 ms more restore than file blobs for one
context. They look names up 7× faster, store a second context for 12% more
instead of 72%, and are the only layout that shares across versions. Reading
all of tcllib's facts back in under 100 ms replaces a cold scan of 185–342 s.

- **Restore**: one read transaction; a range over `files`, a range over
  `analyses` for the context, and a point read per blob, through a per-restore
  cache so a blob shared by many chunks is decoded once.
- **Write**: one write transaction holding the changed `files` and
  `analyses` rows, the new blobs and the `names` changes. Blobs no row
  references are swept during compaction, not on every write.

## The validity key

The key is what the analysis actually read, not a hand-kept list of inputs.

| Layer | Input | Fingerprint | On a change |
|---|---|---|---|
| both | build | build identity, as the directory | other databases |
| both | stored types | schema fingerprint | drop and analyse |
| library | the library's files | manifest identity, as the file name | new database, started from its predecessor |
| library | dialect, analyser inputs, registry, required libraries | context id | a new context in the same database |
| workspace | editor settings, `.tcl-lsp.ini`, default, folder and document dialects, `[workspaceScan] max_files`, script encoding | canonical record of the *resolved* values (everything `FreshAnalyserInputs` holds, plus the dialect selections and the scan budget) | workspace layer analysed again |
| workspace | bundled, user and workspace packs, `tclLsp.specPacks`, `-package-source` files, the deferred-pack set | `pack_key` plus a 128-bit registry identity from `tcl-registry` | workspace layer analysed again |
| workspace | library paths, `TCLLIBPATH` and `TCL_LIBRARY` resolution, discovered installations, `pkgIndex.tcl` and `tclIndex` contents | xxh3-128 of the canonical pre-scan package database | workspace layer analysed again; libraries re-resolved by identity |
| both | a file: its bytes, path and dialect | xxh3-128 of the raw bytes, path, dialect | replay that file |
| both | what its analysis probed: sidecar `<dialect>.tcl.stubs` looked up in every ancestor directory, found or not; anything else read through the store | the probe log: path → absent, or path → xxh3-128 | replay that file |
| workspace | class-factory oracle, source-site namespaces, imported constants, declared surface | fingerprint in `workspace` or in the view key | the existing fixpoint passes re-index what they affect |

Context and global-input records are stored whole, not only hashed, so
`tcl index explain` can say which setting, pack or library changed.

**Recorded reads.** Workspace-indexing rule 7 already routes the scan's file
access through `SourceStore`. A recording wrapper over it captures every read
and every miss made while analysing one file. Two reads bypass the store
today and must move behind it before persistence ships, or a new nearer stubs
file or a tcllib upgrade would leave stale facts:

- sidecar stubs: `std::fs::read_to_string` in `scan_sidecar_stubs`
  (`rust/tcl-binding/src/stubs/directives.rs`), which walks up to
  the filesystem root;
- Tcl installation discovery: `std::fs::read_dir` and environment reads in
  `rust/tcl-ide-workspace/src/tcl_install.rs`.

A `make rust-check` gate then forbids `std::fs` in the analysis crates.

**Hashing on load.** Every workspace candidate file is read and hashed, in
parallel on the blocking pool; a library's files are hashed when it is opened.
Reading is cheap next to analysis (5 ms for all of tcllib with a warm cache),
and the bytes are needed anyway for the salsa source inputs. A `stat`-only
fast path is not part of the design. If it is added after measurement, it
compares length, nanosecond mtime, ctime and inode, and hashes any file whose
mtime falls within two seconds of the last write.

## Restore and replay

1. Open the workspace database in `MultiWriter` mode. If it cannot be opened
   (missing, corrupt, a redb lock-protocol mismatch with another process),
   record the reason and analyse. A corrupt or incompatible file is recreated
   once no other process holds it.
2. In one read transaction, so every row comes from one consistent commit, read
   `meta` and compare the schema fingerprint and the global-inputs record with
   the ones this process resolved. On any difference, analyse the workspace
   layer.
3. Enumerate candidate files as the scan does today (`collect_tcl_files`).
   Read and hash each one, and re-probe its probe log.
4. Install the facts of every file whose hash and probes match, through the
   same publication gates, epochs and generations a scan batch uses. Feed
   their bytes to the salsa source inputs and their `auto_path` rows to the
   package resolver.
5. Attach libraries: for each library an unconditional `package require`
   resolves into, and each listed in `libraries`, hash its manifest, open its
   database and install the facts of the files the requirement reaches, under
   the same gates.
6. Replay changed, added and corrupt entries, in either layer, through the
   closed-file reindex path (`batch_reindex_from_disk_using`). Remove deleted
   files.
7. Run the cross-file passes as today: source rehoming, class-factory sync,
   factory-consumer reindex, subclass methods. On an unchanged restore each
   must find nothing to do. The acceptance test counts per-file analyses, and
   the count is zero.
8. Publish the source-inventory receipt as complete only if every candidate
   was either validated or analysed.

## Writing

- One write transaction per write, with redb's default immediate durability.
  A reader never sees half a write.
- The workspace database is written after the start-up scan publishes (if
  anything was analysed), then after 60 seconds of index quiescence when the
  index generation has moved since the last write. Never on a request path,
  and never dependent on shutdown, since an editor may kill the process.
- A library database is written by whichever server analysed its files,
  one transaction per batch. Writes are idempotent: two servers building the
  same library may duplicate the work, but they write the same rows.
- Rows are computed only from bytes read through the store, never from an
  editor buffer: an open document's row stays the last disk-derived one. That
  holds for an open library file too.
- A write first re-reads `meta`. If another process committed a different
  global-inputs record, the write replaces it, and both processes stay correct
  because each validates on load.
- `meta` records last use at most once a day, so reading a database does not
  write to it. Databases unused for 30 days are deleted, the whole directory
  is capped at 1 GiB, oldest first, and directories of other builds go first.
  Compaction, with the blob sweep, is explicit (`tcl index gc`), plus an
  opportunistic idle step when no other process holds the file.

## Branch notes

Same libraries, schema shape and strategy on both branches; neither reads the
other's databases.

- **`rust`**: `DocumentRecords` already holds plain rows, so `ChunkFacts` maps
  onto it almost field for field, and a restore installs records directly.
  The module sits beside the workspace index in `tcl-lsp-core`; the server
  glue, including the library-context change to on-demand library indexing,
  goes in `tcl-lsp-server`.
- **`work`**: under the one-database rule
  ([caching design](../../work/name-handling/caching-design.md#one-architected-layer)),
  the module lives in the database crate (`tcl-lsp-db`, to become `tcl-db`),
  and the global-inputs record is read off its versioned inputs once the
  registry, packs and profiles are database inputs. The index keeps the actual
  producer (`Arc<AnalysisResult>`) behind each source view. A restored document
  therefore needs a new state: its facts answer fact queries, and an operation
  that needs the producer re-analyses the document's current, already-validated
  bytes. That is a fresh actual analysis, not an owner rebuilt from a label.
  The start-up passes in step 7 must run from facts, or the facts schema grows
  the field they need. The cold scan must also finish first: on `work` it is
  killed for lack of memory on Tk 9.0.4 and on Scid
  ([evidence](#cold-start-without-an-index)).

## Visibility

- **Log:** one start-up line, for example `index: workspace restored 318/322,
  re-analysed 4 (2 changed, 1 added, 1 stub probe changed); libraries tcllib-2.0
  (12 files), tk-9.0.4 (3 files) restored; 41 ms`.
- **Rejection reasons** are typed: `SchemaChanged`, `BuildChanged`,
  `GlobalInputChanged { which }`, `LibraryChanged { library }`, `NewContext`,
  `ContentChanged`, `Added`, `Deleted`, `ProbeChanged { path }`,
  `EntryCorrupt`, `DatabaseUnavailable { cause }`, `VerifyMismatch`.
- **CLI:** the `tcl index` verbs above.
- **LSP and MCP:** an LSP command, `tcl-lsp.indexStatus`, and an MCP tool,
  `index_status`, report the database paths, schema and build, the attached
  libraries, row and byte counts, the last restore's counts and reasons, and
  verification results.
- **Controls:** the setting `tclLsp.workspaceScan.persistIndex` (INI
  `[workspaceScan] persist_index`) is off for one release, then on. The
  environment variables `TCL_LSP_INDEX_CACHE_DISABLE`,
  `TCL_LSP_INDEX_CACHE_DIR` and `TCL_LSP_INDEX_VERIFY` (`off`, `sample` or
  `all`) mirror the SpecTcl cache's.

## Decision rules

1. Delete any database and nothing breaks but start-up time. No database
   condition is surfaced to the user as an error.
2. A schema type never contains an internal type. Conversion is explicit code
   in the persistence module, and the schema fingerprint is derived from the
   schema types.
3. A file read made while analysing a document goes through `SourceStore`, so
   the probe log sees it. An input outside the store belongs in a context or
   global-inputs record.
4. A library is identified by its content, never by a version string or a
   path.
5. Library files are analysed in library context, on the cold path and the
   restore path alike. A fact that needs the consuming workspace belongs to
   the workspace layer.
6. A blob depends only on its chunk: positions are chunk-relative, and
   nothing file-wide is stored in it.
7. A changed global input analyses its layer again. A changed file or probe
   replays that file. There is no other invalidation path.
8. Restored facts are installed through the same publication gates as a scan
   batch. A restore never certifies coverage that it did not validate.
9. Facts are computed from store bytes, never from editor buffers.
10. Derived data is never migrated: a schema fingerprint change drops it.
11. Cold scan and restore-plus-replay produce byte-identical canonical dumps.

## Delivery

The order, tracked on issue #2559:

1. On `work`, make the cold scan finish within v2.2.6's time and memory; a
   restore helps only once a first scan completes.
2. Move the two store bypasses behind `SourceStore`, and add the `std::fs`
   gate.
3. Add the recording `SourceStore` wrapper and the per-analysis probe log.
4. Add the schema types, the `serde-reflection` registry, the generic decoder
   and `tcl index dump --canonical`, with a determinism test (two cold scans
   dump identically).
5. Analyse library files in library context on the cold path, under the
   differential test.
6. Add the workspace database: restore and replay, writing, settings and
   environment variables, `tcl-lsp.indexStatus`, the `tcl index` verbs and the
   MCP tool.
7. Add the library databases: identity, contexts, loading on
   `package require`, starting from a predecessor, and `gc`.
8. Tests:
   - the differential test (cold scan against restore plus replay) over fixed
     edit scripts in CI, including library upgrades and a second workspace
     sharing a library, plus a generator-driven variant that is `#[ignore]`d
     into `make test-exhaustive`;
   - corrupt, locked and foreign-build database tests, for both layers;
   - the issue #2559 end-to-end test: on a second start, zero per-file
     analyses and lower CPU time to idle, and cross-file definition still
     finds a procedure that moved between sessions.
9. Sampled verification in idle time: a mismatch drops the database and logs
   `VerifyMismatch`. Then turn the setting on by default.
10. Later, each only if measurement justifies it: one analysis shared by
    several dialects through recorded registry and grammar reads; analysis
    reuse per top-level command; prebuilt indexes for libraries that have no
    files on disk.

## File-path anchors

- `rust/tcl-ide-workspace/src/workspace_index.rs` — the index the facts restore
  into; `DocumentRecords` lists what `ChunkFacts` must carry.
- `rust/tcl-ide-names/src/workspace_records.rs` — the plain record types.
- `rust/tcl-ide-workspace/src/workspace_index/source_views.rs` — the retained
  producers a restored `work` document lacks until it is re-analysed.
- `rust/tcl-ide-workspace/src/package_resolver.rs` — package roots, the
  libraries this design keys.
- `rust/tcl-lsp-server/src/workspace/library_indexing.rs`,
  `rust/tcl-lsp-server/src/readonly_reference_reports/publication_transactions.rs`
  (`capture_and_publish_library_files`) — on-demand library indexing, where
  library databases are opened.
- `rust/tcl-lsp-server/src/workspace/folder_scan.rs` — `scan_workspace_folders`,
  the cold scan restore must match.
- `rust/tcl-lsp-server/src/workspace/scan_batches.rs` — per-file analysis and
  batch publication.
- `rust/tcl-lsp-server/src/workspace/disk_reindex.rs` — the replay path.
- `rust/tcl-lsp-server/src/workspace/class_factories.rs`,
  `rust/tcl-lsp-server/src/workspace/source_rehoming.rs` — the cross-file passes
  that must be no-ops on an unchanged restore.
- `rust/tcl-lsp-session/src/fresh_analysis_cache.rs` — `FreshAnalysisKey` and
  `FreshAnalyserInputs`, the in-process inputs the context and settings
  records reproduce.
- `rust/tcl-lexer/src/script.rs`, `rust/tcl-source/src/segment.rs` — command
  segmentation, which defines chunks.
- `rust/tcl-source-store/src/vfs.rs` — `SourceStore`, which the recording
  wrapper wraps.
- `rust/tcl-binding/src/stubs/directives.rs`,
  `rust/tcl-ide-workspace/src/tcl_install.rs` — the two reads that bypass the store.
- `rust/tcl-spectcl/src/cache.rs` — the existing disposable cache whose
  conventions (xxh3 keys, environment switches, fall back and never fail) this
  follows.
- `rust/tcl-userdirs/src/lib.rs` — `cache_dir()`.

## Failure modes

- An analysis reads a file outside `SourceStore`: an edit to it never
  invalidates, and the restored facts go stale silently.
- An input is folded into an in-process epoch but not into a context or
  global-inputs record: a settings or pack change survives a restart.
- A library is keyed by its version string or path: a patched or rebuilt copy
  restores another copy's facts.
- A library file is analysed in a workspace's context and stored in the
  library layer: another project sees the first project's procedures.
- A blob holds an absolute position or a file-wide value: an edit above the
  chunk moves the text but not the fact, and navigation lands on the wrong
  line.
- A schema type embeds an internal type, or a value is stored outside the
  traced types: an analyser refactor changes the format without changing the
  fingerprint, and old bytes decode as new types.
- A restore publishes outside the scan's publication gates, or certifies
  inventory coverage it did not validate: rename's absence proofs become
  wrong.
- Facts are taken from an open buffer: unsaved edits leak into the next
  session's index.
- A start-up pass re-analyses on an unchanged restore: correct, but the
  restart saves nothing.

## Evidence

Measured on 4 and 5 December 2026 in a 4-core container with a 16 GB memory
limit. Releases are the published v2.2.5 and v2.2.6 binaries, checked against
their `SHA256SUMS`; `work` is 3eacfac8 built with the `ci` profile (release
optimisation without LTO).

### Cold start without an index

The harness started the server with the corpus as its workspace root, opened
one file, and sampled `/proc/<pid>/stat` every 100 ms. *Settled* is the moment
after both the workspace-scan log line and the opened file's first diagnostics
from which the process stayed below 0.05 cores for 5 s. Each configuration ran
twice in a row; the second start always cost as much as the first.

| Corpus | Build | 4 cores: settled, CPU | 2 cores: settled, CPU | Peak memory |
|---|---|---|---|---|
| Tk 9.0.4 source tree, 252 files | v2.2.5 | 14 s, 25 CPU-s | 17–18 s, 25–26 CPU-s | 0.5 GiB |
| | v2.2.6 | 30–31 s, 60–62 CPU-s | 39–41 s, 59–62 CPU-s | 0.5 GiB |
| | `work` | killed for lack of memory at 489 s, after 631 CPU-s | | 13.3 GiB |
| Scid sources, 111 files | v2.2.5 | 27–32 s, 77–78 CPU-s | 42–48 s, 74–75 CPU-s | 0.6 GiB |
| | v2.2.6 | 46 s, 110–111 CPU-s | 69–71 s, 113–117 CPU-s | 0.7 GiB |
| | `work` | killed for lack of memory at 427–540 s, after 911–981 CPU-s | | 13.3 GiB |
| tcllib 2.0, 1,303 files | v2.2.5 | 185–214 s, 267–301 CPU-s | 194–223 s, 258–290 CPU-s | 1.1 GiB |
| | v2.2.6 | 253–267 s, 401–423 CPU-s | 313–342 s, 462–487 CPU-s | 1.4 GiB |

The issue's reporter measured 69 s and 520 CPU-s on 8 cores, and about 3
minutes and 279 CPU-s on 2 cores, for a 322-file application on v2.2.5. On
`work`, Tk spent 124 s and 262 CPU-s in per-file analysis, 263 s in source
rehoming and 56 s in class-factory sync before it was killed in the subclass
pass; Scid spent 326 s and 783–823 CPU-s in per-file analysis and was killed
in source rehoming. An untraced run behaved the same.

Root discovery includes open documents because editor providers use their
settled source views. A closed document receives a fresh capture when an
indexed source row can name a child or a captured source edge reaches the
document. Publication still checks the current source and configuration.

### Restore cost

The floor a restore can reach was measured as a cold start of a workspace
holding only the opened file: 0.7–2.8 s to settle and 1–5 CPU-s on the
releases, and up to 6 s when the page cache was cold. The restore itself, on
synthetic rows sized from each file's command and procedure counts (tcllib's
extrapolated from Scid's density, an upper bound; the real rows below are
smaller):

| Corpus | Read and hash every file | Open, read and decode the database | Database size |
|---|---|---|---|
| Tk 9.0.4 | 1.4 ms | 10 ms | 1.1 MiB |
| Scid | 1.0 ms | 13–16 ms | 1.3 MiB |
| tcllib 2.0 | 5.2 ms | 68–95 ms | 8.0 MiB |

Hashing used four threads with a warm page cache. Installing restored facts
into the index has not been measured.

### Prebuilt index match rates

Ubuntu 24.04's `libtcl8.6`, `libtk8.6` and `tcllib` packages were extracted
without running them, and each Tcl source and index file's SHA-256 compared
with every file of the oracle trees. Matching against all five oracle versions
instead of the nearest one changed none of the figures.

### Dialects

The `tcl` CLI at `work` 3eacfac8 ran `symbolgraph --json` (definitions,
variable and procedure references, package requires) and `diag --json` on one
file at a time under each dialect. A fact row is one definition, reference,
require or diagnostic; rows were compared as multisets. The tcllib sample is
120 of its 797 module files, chosen with a fixed seed. Diagnostics agreed in
82% (8.5 against 8.6), 94% (9.x against 8.6) and 96–100% (Tk, Scid) of files.

### Versions

A splitter ran each file through `info complete` without evaluating it,
recursing into literal `namespace eval`, `oo::class` and `oo::define` bodies,
and hashed each top-level command together with its enclosing namespace or
class. Shares count bytes, with duplicates within one version removed.

### Database layouts

The same CLI output for Tk 9.0.4, Tk 9.1.0, tcllib 1.21 and 2.0, the Tcl 9.0.4
script library and Scid supplied definitions, variables and references.
`symbolgraph` reports only calls between procedures of one file, so
invocation rows were added at the per-KiB rates the `work` scan trace
measured (12.4 for Tk, 11.6 for Scid), generated from each chunk's hash so
that identical chunks get identical rows. Seven tcllib files across the two
versions (generated parsers, the file-type tables and an image decoder) were
left out because the `work` CLI took over 120 s on each.
Sizes are after full compaction. Each restore was checked against the input
facts, and every layout reproduced them exactly. On Tk 9.0.4 (22,000 rows) the
chunk layout took 0.6 MiB, 19 ms to write, 8 ms to restore and 5 ms for 1,000
lookups; on Scid (70,000 rows), 1.0 MiB, 60 ms, 25 ms and 9 ms.

## Discoverability

- [Design doc index](../README.md)
- [workspace-indexing.md](../contracts/workspace-indexing.md) — what the index
  holds and how a live session keeps it current; this page covers carrying it
  across processes.
- [lsp-source-store.md](../contracts/lsp-source-store.md) — the store every
  recorded read goes through.
- [spec-packs.md](../registry/spec-packs.md) — the compiled-pack cache and the
  pack-set key.
- [shared-utility-contracts-rust.md](../contracts/shared-utility-contracts-rust.md)
  — the segmentation owner that defines chunks.
- [lsp-performance.md](lsp-performance.md) — how to measure the start-up cost
  this removes.
