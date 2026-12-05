# 290: split tcl-lsp-server

Status: designed 26 November 2026. Plan item 290. Reopens the decision in
[build-test-cost](../../work/build-test-cost/current-state.md) ("Decided
against": splitting `tcl-lsp-server`). Builds on [289](289-lsp-core.md) (the
feature crates) and item 286 (`tcl-db`). [295](295-hub-crates.md) builds on
it.

## Problem

`tcl-lsp-server` is 120k lines in `src`: 70k production, 50k in test files
and modules, plus 56k in `tests/`. `lib.rs` is 1,359 lines; the 73k-line
`lib.rs` the old decision described is gone. `Backend` is
`{ state: Arc<BackendState>, analysis_cooperation }` (`lib.rs:522`), and
`BackendState` (`lib.rs:537–1111`) has 89 fields. 409 methods sit in
`impl Backend` blocks in 120 files across 22 top-level modules.

The old decision held that a module split buys nothing (one crate is one
compile unit) and a crate split means untangling `Backend`. Both are still
true, but the goal has changed: an edit to hover handling rebuilds the whole
server, and the server's cone is 202 crates (deduplicated, normal), 35 of
them workspace crates. It links every domain crate for a handful of
commands:

| Dependency | Used in |
|---|---|
| `tcl-bigip` | `commands/bigip_rules.rs`, `commands/bigip_objects.rs`, `protocol/lifts.rs`, `diagnostics/f5_models.rs`, `navigation/references.rs`, `document_features/requests.rs` |
| `tcl-bigip-query` | `commands/bigip_objects.rs` |
| `f5-xc` | `commands/xc_translate.rs`, `diagnostics/report.rs` |
| `tcl-explorer`, `tcl-diagram` | `commands/document_views.rs` |
| `tcl-spectcl` | 15 files (pack reload, notices, diagnostics delivery, the VFS) |
| `salsa` | 21 files, though the database is `tcl-lsp-db`'s |

`tcl-spectcl` links `tcl-spec-hooks`, `tcl-engine-tclvm`, `tcl-vm` and
`tcl-codegen`, so the language server links the VM.

### How tangled `Backend` is

Measured over production code (26 November 2026):

- **Methods.** Of the `self.method()` calls between modules, 74 cross from
  one top-level module to another. The targets are few: `dialects` (dialect
  resolution, 22 methods), `analysis` (getting an analysis), the transform
  ledger (`document_transform`), and `readonly_reference_reports`.
- **Fields.** 41 of the 89 fields are touched by more than two modules. The
  shared core is small: `client` (10 modules), `documents` (14), `store`
  (16), `db` (17), `db_files` (13), `workspace_index` (14),
  `analyser_inputs_gate` (14), `class_factory_generation` (11). Most others
  belong to one module: `configuration` owns about 30 settings fields,
  `source_publication` the `live_publication_*` and `db_tombstones` fields,
  `diagnostics` the `diag_*` and `closed_diag_*` fields, `semantic_tokens`
  its four `semantic_tokens_*` fields.

So the state splits by owner, and a small set of services is shared.

## Design

Inherent `impl Backend` blocks cannot cross crates. The split replaces them
with a session type that owns the state in parts, and handler crates of free
functions over it. Ranks are in brackets.

| Crate | Takes | Prod |
|---|---|---|
| `tcl-session` (layer 7, rank 1; shared) | `dialects.rs`'s selection (783 lines: detector, document, folder, ini and session precedence, item 109); `configuration`'s stack and resolution (`global_settings`, `folder_settings`, `formatter_settings`, `resolved_settings`, `setting_parsers`, `feature_toggles`; item 113); the rename tier plan from `rename/tiers.rs` (item 104) | about 3.5k |
| `tcl-lsp-session` [1] | `BackendState` as `Session`, holding a `tcl_session::Session`; `analysis`, `configuration`'s LSP half (`reload`, `requests`: `workspace/configuration` and `didChangeConfiguration`), `tracked_locks`, `rt`, `analysis_cooperation`, `fresh_analysis_cache`, `diagnostic_read_cancellation`, `environment_notice`, `path_glob`, `vfs`; `uri_norm::DocumentPath` and `protocol`'s position lifts (`lift_lsp_range`, `line_col_to_byte_offset`) | about 6k |
| `tcl-lsp-documents` [2] | `documents`, `source_publication`, `document_transform`, `file_rename_publication_custody`, `closed_scan_input_custody`, `provider_source`, `recovery_source`, `rewrite_wire` | 9.3k |
| `tcl-lsp-workspace` [3] | `workspace`, `spec_packs`, `studio_source`, `package_source` | 8.2k |
| `tcl-lsp-diagnostics` [4] | `diagnostics`, `current_diagnostics`, `proposal_diagnostics`, `workspace_diagnostic_sources`, `policy_truth_table` | 11.9k |
| `tcl-lsp-navigation` [4] | `navigation`, `readonly_reference_reports`, `rename`, `method_families`, `code_actions`, `semantic_tokens`, `document_features` | 24.9k |
| `tcl-lsp-commands` [5] | `commands` (BIG-IP, XC, explorer and diagram views, fix-all, catalogue queries) | 3.2k |
| `tcl-lsp-server` [6] | `language_server` (`impl LanguageServer`), `protocol` (capabilities, request plumbing), `service`, `stdio_pump`, `exit_watchdog`, `transport_liveness`, `uri_norm`, `main.rs` | 2.6k |

`tcl-session` is not a server crate. It is the shared session of decision
D-M: the server, the CLI and MCP all select dialects, layer configuration and
plan rename tiers through it, so none of the three has its own (items 104,
109, 113 and 204). It sits at layer 7, rank 1, beside `tcl-ide-model`, and
holds plain data and pure functions: no `salsa`, no `tokio`, no LSP types.
The rename tiers themselves run in `tcl-ide-edit` over the plan it returns.
`tcl-lsp-session` holds only LSP state. 290 creates `tcl-session` as it moves
these modules out of `Backend`; the CLI and MCP switch to it afterwards, so
no earlier extraction waits for it.

The crates as a graph. Handlers depend on the session and never on the
transport; the commands crate alone holds the domain tools; only the session
names the database.

```mermaid
flowchart TB
  bin["tcl-lsp-server binary"]
  wasm["tcl-lsp-server-wasm, -wasi"]
  transport["tcl-lsp-server: transport [6]"]
  commands["tcl-lsp-commands [5]"]
  navigation["tcl-lsp-navigation [4]"]
  diagnostics["tcl-lsp-diagnostics [4]"]
  workspace["tcl-lsp-workspace [3]"]
  documents["tcl-lsp-documents [2]"]
  session["tcl-lsp-session [1]"]
  shared["tcl-session (layer 7)"]
  db["tcl-db"]
  ide["tcl-ide-* feature crates"]
  spectcl["tcl-spectcl"]
  domainTools["tcl-bigip, tcl-bigip-query, f5-xc, tcl-explorer, tcl-diagram"]
  tower["tower-lsp-server"]
  bin --> transport
  wasm --> transport
  transport --> tower
  transport --> commands
  transport --> navigation
  transport --> diagnostics
  transport --> workspace
  transport --> documents
  commands --> session
  navigation --> session
  diagnostics --> session
  workspace --> session
  workspace --> documents
  documents --> session
  session --> db
  session --> shared
  navigation --> ide
  diagnostics --> ide
  commands --> domainTools
  workspace --> spectcl
  diagnostics --> spectcl
```

`tcl-lsp-navigation` is the largest at 25k. It holds every read-only request,
which share `readonly_reference_reports`' publication transactions (rename
calls them 6 times, navigation 4). It splits further if item 259's
measurement shows hover and rename edits worth isolating.

### Interfaces

```rust
// tcl-lsp-session
pub struct Session {
    pub client: Arc<dyn ClientSink>,
    pub shared: tcl_session::Session, // DialectState, the configuration stack, the rename tier plan (D-M)
    pub documents: Documents,        // documents, store, edit_order, transforms
    pub workspace: WorkspaceState,   // index, package resolver, scan gates, rehoming
    pub packs: PackState,            // the pack watcher: sets tcl-db's UserPack inputs
    pub db: DbState,                 // tcl-db handle, files, project, tombstones, gates
    pub diagnostics: DiagnosticState,
    pub tokens: TokenState,
    pub plugins: Plugins,            // 289's contributors, set by the entry point
}
impl Session {
    pub fn dialect_for(&self, uri: &Uri) -> ResolvedDialect;   // delegates to tcl_session
    pub async fn analysis(&self, uri: &Uri) -> Result<Arc<DocumentAnalysis>, Cancelled>;
    // DocumentAnalysis carries the document's DocumentFacts and ContextIntervals
    pub fn generation(&self) -> Arc<Generation>;   // the current one, packs included; was registry_for
}
pub trait ClientSink: Send + Sync {          // what handlers send to the editor
    fn publish_diagnostics(&self, uri: Uri, diags: Vec<Diagnostic>, version: Option<i32>);
    fn refresh_semantic_tokens(&self);
    fn log(&self, level: MessageType, text: String);
    async fn apply_edit(&self, edit: WorkspaceEdit) -> Result<bool, ClientError>;
}
pub trait CommandHandler: Send + Sync {
    fn names(&self) -> &'static [&'static str];
    async fn execute(&self, session: &Session, name: &str, args: Vec<Value>)
        -> Result<Option<Value>, ServeError>;
}

// tcl-lsp-navigation (each handler crate alike)
pub async fn hover(session: &Session, params: HoverParams) -> Result<Option<Hover>, ServeError>;
```

- Handler crates depend on `ls-types` (the protocol types), not on
  `tower-lsp-server`. `ServeError` maps to `jsonrpc::Error` in the transport.
- `ClientSink` hides `tower_lsp_server::Client` (named in 10 modules today).
  The transport implements it; handler tests use an in-memory sink.
- `CommandHandler` lets `tcl-lsp-commands` register its commands. The
  transport routes `workspace/executeCommand` by name. A build without
  BIG-IP tooling leaves the BIG-IP handler out.
- A request crosses the crates in one direction. Hover, for example:

```mermaid
sequenceDiagram
  participant Editor
  participant Transport as tcl-lsp-server (transport)
  participant Nav as tcl-lsp-navigation
  participant Session as tcl-lsp-session
  participant Db as tcl-db
  participant Assist as tcl-ide-assist
  Editor->>Transport: textDocument/hover
  Transport->>Nav: hover(&session, params)
  Nav->>Session: analysis(uri)
  Session->>Db: query (salsa)
  Db-->>Session: analysis
  Session-->>Nav: Arc of DocumentAnalysis
  Nav->>Assist: hover over the input
  Assist-->>Nav: hover content
  Nav-->>Transport: Ok(Some(Hover)) or ServeError
  Transport-->>Editor: result, or ServeError as jsonrpc::Error
```

- The `Backend` type stays, in the transport crate, as
  `Backend { session: Arc<Session>, cooperation }`, so the WASM transports'
  uses (`tcl_lsp_server::Backend`, `service`, `rt`, `analysis_cooperation`,
  `uri_norm`, `vfs`) keep their paths or move to `tcl_lsp_session` re-exported
  once from `tcl_lsp_server`. That single re-export is the only one allowed:
  the transport is what the facades are for.

The hover path shows the change. Today the trait method in the transport
calls an inherent method that lives in `navigation/requests.rs`; after, it
calls a free function in another crate.

**Before:**

```rust
// tcl-lsp-server/src/language_server.rs
async fn hover(&self, params: HoverParams) -> jsonrpc::Result<Option<Hover>> {
    self.serve_hover(params).await
}

// tcl-lsp-server/src/navigation/requests.rs:920
impl Backend {
    pub(crate) async fn serve_hover(&self, params: HoverParams) -> jsonrpc::Result<Option<Hover>> {
        if !self.feature_enabled("hover", &params.text_document_position_params.text_document.uri).await {
            return Ok(None);
        }
        // …
    }
}
```

**After:**

```rust
// tcl-lsp-server (transport)
async fn hover(&self, params: HoverParams) -> jsonrpc::Result<Option<Hover>> {
    tcl_lsp_navigation::hover(&self.session, params).await.map_err(jsonrpc::Error::from)
}

// tcl-lsp-navigation
pub async fn hover(session: &Session, params: HoverParams) -> Result<Option<Hover>, ServeError> {
    if !session.feature_enabled("hover", &params.text_document_position_params.text_document.uri).await {
        return Ok(None);
    }
    // …
}
```

### Back-edges to clear

With the ranks above, the cross-crate references that point the wrong way
(`crate::` paths and `self.` calls, production code):

| From → to | Count | Fix |
|---|---|---|
| handlers → transport (`uri_norm::DocumentPath` 20, `protocol::lift_lsp_range` 5, `bounded_client_request` 3, `line_col_to_byte_offset` 2) | 42 | move to `tcl-lsp-session` |
| `analysis`, `configuration` (session) → `spec_packs`, `workspace`, `documents` | 8 | the current-registry lookup and pack-path settings move into `PackState` in the session; the two document lookups become `Documents` methods |
| `workspace` → `diagnostics`, `navigation` | 8 | a diagnostics reschedule and a reference refresh become session events (`Session::invalidate`) that the higher crates subscribe to |
| `documents` → `workspace` | 1 | `uri_under_folder` moves to the session |
| `navigation` → `diagnostics` | 2 | the shared diagnostic-subject lookup moves to `tcl-ide-diagnostics` |

### Domain code and the database

- `tcl-lsp-commands` is the only server crate that depends on `tcl-bigip`,
  `tcl-bigip-query`, `f5-xc`, `tcl-explorer` and `tcl-diagram`. The four
  other files that name `tcl-bigip` (`protocol/lifts.rs`,
  `diagnostics/f5_models.rs`, `navigation/references.rs`,
  `document_features/requests.rs`) go through 289's adapter (`tcl-ide-f5`)
  instead. `diagnostics/report.rs`'s `f5-xc` use becomes a `FindingSource`.
- `salsa` is named only in `tcl-lsp-session` and `tcl-db` (overview rule 7).
  The 21 files that name it today use `salsa::Setter` on inputs, `Cancelled`
  and the database handle; they go through `DbState`'s methods.
- `tcl-spectcl` is named by `tcl-lsp-workspace` (pack reload, discovery) and
  `tcl-lsp-diagnostics` (pack notices). The session holds the active pack set
  in `PackState` so navigation can work from the published generation.
- **`PackState` is the pack watcher** (coordinator decision D-C). There is one
  owner of the pack set: `PackState` watches the pack files, the workspace's
  `tclpkg.lock` and each document's `# tcl-lsp: stub` lines, and sets `tcl-db`'s
  inputs (one `UserPack` per pack, a per-file `UserPack` for a document's
  stubs, the lockfile's tiers). `tcl-db` builds the generation from them. The
  session holds no registry of its own: `registry_for(uri) ->
  Arc<CommandRegistry>` becomes `generation()`, and a handler builds the
  document's `FactView` from it and the analysis's entry selection, so hover
  and diagnostics read the same facets.
- Until items 480 and 484 exist, `registry_for` and today's reload stay as
  they are. The split moves them unchanged and does not wait for them.

### Decisions

- **A session type with owned parts, not traits per handler group.** The
  fields already cluster by owner; a struct of parts keeps borrow and lock
  structure as it is (each field keeps "its original locks and ownership",
  as `lib.rs:534` says) and makes the move mechanical.
- **Free functions, not extension traits.** A trait per crate on `Session`
  would read like today's methods but hide which crate a call goes to.
- **Transport on top, thin.** Everything that knows `tower-lsp-server`,
  tokio's runtime and stdio is one 2.6k crate, so the WASM and WASI
  transports share the rest unchanged.

### Open questions

- **Does `Session` stay `Arc<Session>` with interior locks, or move to
  per-part `Arc`s?** Measured by the lock-contention benchmark in
  `tracked_locks` and the LSP latency suite; change only if a part's lock is
  shown to serialise unrelated requests.
- **Do handler crates need tokio?** 29 modules name `tokio::` today, mostly
  `sync`. If they need only `sync` primitives, the handler crates take
  `tokio` with `default-features = false, features = ["sync"]`, which builds
  on every wasm target. Settled by `rg 'tokio::' --type rust` after the move.

## Work list

1. Introduce `ClientSink` in place of direct `Client` use; implement it for
   `Client` (still one crate).
2. Regroup `BackendState`'s fields into the part structs (still one crate);
   `Backend` derefs to `Session`.
3. Clear the back-edges in the table.
4. Turn each module's `impl Backend` methods into free functions over
   `&Session`, one module group per change.
5. Introduce `CommandHandler`; move `commands` behind it.
6. Extract `tcl-lsp-session`, then the documents, workspace, diagnostics,
   navigation and commands crates, then reduce `tcl-lsp-server` to the
   transport. Rewrite every consumer; no re-export but the one above.
7. Split the tests: each handler crate's tests run against `Session` with an
   in-memory `ClientSink`; tests that drive JSON-RPC stay in the transport
   crate (`tests/`, 56k lines, is mostly these).
8. Regenerate `tcl-lsp-server-wasm`'s and `tcl-lsp-server-wasi`'s lockfiles
   and build both (`make lsp-server-wasm`, `make lsp-server-wasi`).

## Verification

Done when the seven crates build, the rank gate passes, and:

- no crate but `tcl-lsp-server` names `tower_lsp_server`;
- no crate but `tcl-lsp-session` (and `tcl-db`) names `salsa`;
- no crate but `tcl-lsp-commands` depends on `tcl-bigip`, `f5-xc`,
  `tcl-explorer` or `tcl-diagram`;
- dialect selection and the configuration stack are in `tcl-session`: no
  `tcl-lsp-*` crate defines today's precedence functions
  (`session_dialect_from`, `merged_folder_dialect_overrides`,
  `dialect_for_open`, `dialects.rs:50,61,334`), and `tcl-cli` and `tcl-mcp`
  call the same `tcl-session` functions;
- the LSP end-to-end partitions, `npm run test:web` and the WASI host test
  pass.

Record:

- rebuild count and time for an edit to `navigation/hover.rs` (today the
  whole server; target `tcl-lsp-navigation` and the transport);
- each crate's deduplicated normal dependency cone, excluding the crate
  itself. The native transport may have up to 464 dependencies with the
  shipped catalogue installed. Measure it with locked Cargo on
  `x86_64-unknown-linux-gnu` and record the browser and WASI counts too;
- request latency on the LSP benchmark (the `lsp-client` skill), release
  build, before and after: free functions and the extra indirection through
  `ClientSink` must not show.

## Risks

- **Concurrent edits.** Agents edit this crate daily. Each step is one
  mechanical change landed quickly, after other work stops at a clean point.
- **Lock order.** Regrouping fields must not change which lock is taken
  first. `tracked_locks` records order; its checks run on every step.
- **WASM.** The browser build compiles every handler crate for
  `wasm32-unknown-unknown`. A handler crate that picks up a native-only
  dependency breaks only the browser build, which CI runs in a separate job.
  The rank gate's per-crate target check (no `tokio` runtime features below
  the transport) catches it earlier.

## Corrections to the overview

- Build-test-cost's "73k-line `lib.rs`" is history; the plan item already
  says 1,359 lines. Production code is 70k of the 120k.
- The plan item's "120 files" is verified (120 files contain
  `impl Backend`), with 409 methods in them.
- The plan item puts the handler groups "over `tcl-db` and `tcl-lsp-core`".
  After 289 they sit over `tcl-lsp-session`, which holds `tcl-db`, and over
  the `tcl-ide-*` crates each group needs.
- Item 206 names `tcl-lsp-core` as the owner of items 109 and 113. 289
  dissolves that crate; the owner is `tcl-session`.

## Review fixes (26 November 2026, deep review)

- **W5:** `tcl-lsp-session` holds only LSP state. Dialect selection, the
  configuration stack and the rename tier plan move to a shared
  `tcl-session` (decision D-M, layer 7 rank 1), which the CLI and MCP also
  use. 290 creates it, and no earlier extraction waits for it (owner
  priority).
- **C1 (workspace side):** `PackState` is the single pack watcher. It sets
  `tcl-db`'s `UserPack` inputs (packs, document stubs, lockfile tiers), and
  `registry_for -> Arc<CommandRegistry>` becomes a generation from which
  handlers build a `FactView` (decision D-C).

## As built

On 4 December 2026 the shared dialect precedence, INI configuration stack
and rename tier order moved into `tcl-session`. The LSP host, CLI and MCP
call the shared policy where they resolve those inputs. The language-server
session owns the outbound client interface, runtime, source provider,
tracked document store, edit ordering, workspace roots and scan readiness,
workspace index and package resolver, database state and memoised document
reads, global and per-folder analyser inputs and project membership, sidecar and
registry epochs, published packs and watcher records, environment notices,
settings requests and coalescing, source input updates and retirement,
tracked factory hover inputs, semantic-token convergence state, and the
bounded fresh and structure-only analysis cache with sidecar currency.
It also owns the live publication commit gate, progress notifications,
invalidation epochs and per-URI currency guards.
The session supplies tracked class factories and cross-file call sites to
uncached analysis, and supplies namespace exports from the workspace index.
Workspace state retains discovered Tcl installations, configured library
paths and the scan budget.
It also owns the dialect defaults, explicit settings and overrides, and
captures their fallback and folder inputs for open and closed documents.
It mutates the live source, published path and tombstone maps together
under the transport's publication locks.
It reads and normalises editor payloads before the host applies them. The
shared session handles INI configuration layers and precedence. The LSP
session supplies the tracked analysis input for document-bound Explorer
requests.

`tcl-lsp-session::workspace_evidence` captures the tracked database, source
handles, project membership and revision together. It computes pending
cross-file call-site evidence using the snapshot, the checked queries in
`tcl-lsp-db` and the path resolution in `tcl-ide-workspace::source_graph`.
It applies pending updates only after checking the captured revision on the
live database. [Session implementation](../../../rust/tcl-lsp-session/src/workspace_evidence.rs)

The host takes the rehoming and live publication gates for capture, releases
them before scheduling the worker, and uses the applied changes to reschedule
diagnostics. Proposal diagnostics uses the same capture under its proposal
guards before validating and building the detached inputs.
[Project inputs](../../../rust/tcl-lsp-server/src/workspace/project_inputs.rs)
and [proposal diagnostics](../../../rust/tcl-lsp-server/src/current_diagnostics/proposal.rs)

The documents crate owns open-buffer state, ordered UTF-16 edit batches,
checked path admission, canonical file URIs, store-backed publication guards,
saved snapshot construction, bounded transform receipts and file-rename input
snapshots and publication guards over the session locks. It commits admitted
disk batches to the database source maps, project and index under one path
lease, using the existing session helpers and the workspace index type from
`tcl-ide-workspace`. The transport schedules disk publication, acquires the
guards, classifies candidates against the open document map and reports the
outcome. For live edits, opens and dialect changes, the documents crate owns
the source and project write and runs the host's derived-state callback under
the same path lease. The host acquires the guards, schedules retries and
analysis, and updates document readiness for the current revision.
Documents also checks retained library sources against the open-buffer
snapshot that the host has admitted for workspace and navigation requests.

The workspace crate owns candidate discovery,
bounded scans, package indexing and search paths, source-graph path resolution,
watched-file event classification, and SpecTcl pack discovery, loading and
overlay installation. The workspace crate also owns the external pack and
pack-extension registrations and the Studio source lease, admission,
publication snapshot and confirmation. It owns the settled pack report,
projects loaded pack details and extension advertisements, and selects
the registry from the published pack snapshot. The session captures
fresh analyser inputs, and the documents crate analyses the source
through its admission receipt. The host schedules the worker and checks
the result before publication. The diagnostics crate folds diagnostic policy layers,
captures and revalidates its workspace source inputs, assembles and renders
reports, formats optimiser rewrite groups, schedules workers and coalesces
outbound messages. It also issues pull result IDs, renders document and
workspace pull replies from the currently admitted reports, and bounds
closed-file badge retention. It computes package availability for W120
and supplies the inherited source requirements used by W123. The host
selects the folder configuration and supplies the package resolver read.
The navigation
crate answers snapshot and conditional factory hover, projects captured
source-view definitions and references, computes folding and outlines, and
formats navigation responses, code actions and full, range and delta semantic
tokens. Navigation plans code actions using the diagnostic report and the
workspace export snapshot. The host checks the action's source and workspace
currency before returning the response.
Navigation also projects logical call hierarchy advice and issues its
source-bound item receipts while the host holds the publication lease.
The commands crate owns typed execute-command routing,
Tk and Explorer request validation, INI export rendering, registry queries,
diagnostic minimisation, and BIG-IP, XC, Explorer and diagram computation.
It also computes and renders minify, optimise and unminify results. The
server retains source admission, policy resolution and transform receipts.
Source and version checks still surround those calls. The F5 adapter owns
model validation, object references and document links.
The server schedules Studio reloads and diagnostics, checks reload currency
and publishes pack changes. The session owns pack publication and watcher state with the
payload type supplied by the host. Navigation's normal dependency tree now
omits the SpecTcl loader. The transport applies configuration and still names
`tcl-lsp-db` when assembling publication locks. The session owns the direct
Salsa dependency.
The session prepares checked analysis input for completeness and runs the
incomplete-source recovery workers. It owns semantic-token refresh coalescing,
repeat suppression and per-document convergence claims. The documents crate captures configured
package-provider inputs, retains their inventories, and checks proposal
source currency. Normal, direct and proposal reports keep their existing
choice of provider and cache lifetime. The host supplies the folder
configuration projection and its existing closed-file dialect policy.
The native, browser and WASI hosts use the shared transport service.
Only the transport package directly depends on `tower-lsp-server`.
Handler lookups call the registry directly. The native executable is the
only source in the package that calls the catalogue to install its surfaces.
Each Wasm host installs the catalogue at its own entry point. The transport's
catalogue dependency is native-only. The transport has 239 browser-target
dependencies and 232 WASI-target dependencies after item 255, excluding
the package itself.

The native normal dependency cone contains 462 dependencies at `2a7f57ca4`
and contained 454 immediately before item 290. The count reached 463
after item 254 extracted `tcl-lowering`. Item 255 adds `tcl-analysis` as the
only addition across the three target graphs, bringing the native count
to 464 at `2b32f8bf`.
On 4 December 2026 the owner authorised revising the original limit of
202 with the shipped catalogue retained. The revised maximum is the
measured 464. At `479ca44d1`, 238 of the
462 dependencies came exclusively through the catalogue, including all
235 `tcl-lib-*` crates. Item 307 covers the separate, conditional move
of library surfaces to images. The measured hover edit
rebuilds navigation, transport and the server integration host. Item
594 tracks the increase in elapsed time. The pre-split release build stops at the compiler import errors in item 570
before the paired benchmark can measure request latency. The seven owners and their host verification are tracked in
the [handover](../../work/name-handling/handover/290/README.md).

A local comparison with the existing item 570 import fixes on the
pre-split checkout produced synthetic release measurements. The small
workspace yielded valid requests in both orders, with a repeated
increase in edit-to-definition time. The corpus runs lost both servers
during the scan and supplied no usable navigation timings.
[Local release measurements](../../work/name-handling/handover/290/README.md#local-release-measurements-on-4-december-2026)

The transport still names `tcl-lsp-db` for file handles, analysis inputs
and publication guards. Session owns the tracked database state, the
document source and project updates, and package provider database
capture and currency. Documents keep path admission and index
publication through that API. Session is the sole Salsa consumer among
the seven.

On 4 December 2026 the shared session took feature toggle policy. The
LSP session took live global and folder settings, their diagnostic
layers and request work permits. Documents now waits for and reads the
admitted source snapshot. Navigation runs selection range and linked
editing requests over the host's settings, snapshot and analysis
services.

Diagnostics owns the standing SpecTcl notice layer and validates the
loader, live buffer and registry before merging notices with a report.
The transport still stages pack reloads and retains the locks needed
for the publication transaction. It also retains document admission,
joint cache validation and much of the request and worker scheduling.
The source census at `17c0ff9a0` counts 51,087 lines across server Rust
paths without `test` in their names and 115 paths with inherent
`Backend` methods. [Handler handover](../../work/name-handling/handover/290/README.md)

Workspace owns candidate dispatch, decoding, analysis and coverage
classification for its bounded scan. The host still checks final
publication currency and announces readiness.
[Scan handover](../../work/name-handling/handover/290/README.md#workspace-scan-candidate-custody-on-4-december-2026)

Session runs the tracked base analysis, project callback and compiler
diagnostic queries. It owns each worker's database snapshot and its
cancellation evidence. The host schedules those passes and handles
reporting and settlement. Diagnostics renders the overlay miss message.

Session checks the retained Logical reporting context used by navigation
and diagnostics. Navigation selects a candidate under the current workspace
index read. Workspace holds the Logical source-candidate evidence. Diagnostics
owns cross-file arity reports and W123 refinement for workspace declarations
and package providers. Push and pull use the same functions. The host still
admits the report against the captured source, workspace and package evidence.

Documents selects the checked open-buffer or published path and runs the
analysis lookup for that source. Session pairs the published path receipt
with its tracked source under the source map lock. Documents checks the
path, inputs and workspace factory generation before reusing tracked
analysis. Its fresh fallback owns the worker, retry and cache admission.
The host supplies the epoch, transport progress and error conversion.

Diagnostics serves document and workspace pulls and owns the bounded
retry policy for direct reports. The host still captures and jointly
revalidates report provenance under its publication locks. It passes
each admitted report to Diagnostics before rendering the wire response.

Navigation serves whole-document and range formatting with the admitted
source and its original terminators. The server supplies the resolved
formatting settings after analysis. Request indentation wins over the
settings. Format-on-save still runs through the document handler.

Session applies and resolves the formatting settings, source-style width
and built-in signature exclusions. The longest matching workspace folder
supplies overrides. Commands read the global formatter width for effective
configuration and INI export.


On 4 December 2026 the seven-crate split and shipped host wiring were
completed at the agreed scope. Native retains the catalogue at the
approved 464-dependency ceiling. Browser and WASI measure 239 and 232.
Workspace Clippy, the crate-layer generation check and 15 public
contracts passed. The full gate set matched the concurrent base's two
compiler failures. The named integration comparisons and release
host results are recorded in the handover. Item 644 continues the
remaining handler extraction and the release corpus measurement.
[Close-out evidence](../../work/name-handling/handover/290/README.md#close-out-local-verification-on-4-december-2026)

The later compiler merge `a5aa58066` brings the native count to 466.
The close-out regenerated both standalone host lockfiles and measured
241 browser and 234 WASI dependencies. Item 647 records the native
limit follow-up for the compiler graph.

## Remaining transport extraction (item 644)

On 4 December 2026 the owner moved the remaining extraction to item 644.
At `577941d53`, the transport contains 49,614 lines across 162 Rust paths
under `rust/tcl-lsp-server/src` without `test` in their path names. Of
those, 115 have inherent `Backend` implementations. The original
approximately 2,600-line transport target applies to item 644. The
shipped catalogue remains on the native host. The approved native limit
is 464. Browser and WASI measure 239 and 232 dependencies, respectively.
[Plan](../../work/name-handling/plan.md)

1. **Session and Documents.** Move remaining editor and resource
   configuration ownership, edit and workspace readiness coordination,
   tracked document transforms and joint publication checks into their
   existing owners. Route the transport's direct `tcl-lsp-db` access
   through Session. Preserve the source, lease and generation checks
   across capture, worker execution and final publication.
2. **Workspace and Diagnostics.** Move folder, watcher and pack reload
   orchestration, source refresh and readiness into Workspace. Move
   source-bound diagnostic capture, direct and proposal report work,
   cache and delivery transactions into Diagnostics with Session supplying
   tracked reads. Keep the established document, database and publisher
   lock order and progress notifications.
3. **Navigation and Commands.** Move the remaining hover, definitions,
   references, workspace symbols, rename, method families, completion,
   signature help, inlay hints, links and command orchestration into
   their owners. Retain the existing source currency checks and public
   error and result shapes. Keep native, browser and WASI routing on the
   shared framed service.
4. **Verification.** Recount the transport and the target dependency
   cones, regenerate the rank policy from the ledger and compare complete
   test failure names against the new base. Re-run release latency with
   a corpus the hosts can finish. Items 594 and 638 record the measured
   build-time and edit latency differences. Item 286 covers the database
   home. Items 480 and 484 cover the registry read interfaces.
