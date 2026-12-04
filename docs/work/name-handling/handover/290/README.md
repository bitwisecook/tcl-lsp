# 290 · LSP session, handlers and transport

## Survey

The starting server has 120 files with inherent `Backend` methods. Its
fields already cluster in `BackendState`, with separate ownership for
documents, the database, diagnostics and configuration. JSON-RPC service
and stdio transport, native and browser request scheduling, and client calls
currently sit beside feature handlers. Twenty-one source files spell
`salsa::`. Workspace publication currently schedules diagnostics and
reference refresh directly.

The design places feature inputs in the session and requires that the
database stop naming IDE feature queries. Item 286 owns that database
boundary. The survey will refresh the database and feature seams after
item 289. Today the server uses the retained registry and reload logic.
Generation-backed pack inputs and file facts follow items 480 and 484.

## Work packages

1. Separate host-independent dialect precedence, configuration layering
   and rename planning into `tcl-session`. Keep the LSP client messages
   and transport types with server code. Wire the same session policy
   into the CLI and MCP where they select these settings.
2. Introduce the client and command interfaces in the current server
   before moving the state. Preserve request cancellation, deferred
   operations, publication currency and host-specific runtime behavior.
3. Extract `tcl-lsp-session` with database and pack state. Move
   path and position helpers to the session and narrow DB consumers
   to owned operations. Route workspace invalidation through the session
   so diagnostics and navigation can subscribe at their own level.
4. Extract the documents, workspace, diagnostics, navigation and
   commands handlers in rank order. Move feature calls to free functions
   over the session. Route feature domain behavior through the adapters
   from item 289, and keep command-domain tooling in the commands host.
5. Keep protocol/service, capability registration and stdio in the
   transport. Drive handler tests through an in-memory client sink and
   keep JSON-RPC tests at the actual native, browser and WASI seams.
6. Apply the item 280 checklist, regenerate the Cargo deny block and
   check root and host lockfiles. Record clippy, xtask gates and named
   integration comparisons, browser and WASI host tests, dependency
   cones, edit rebuild counts and request latency.

## State on 3 December 2026

Initial survey only. Update against the item 289 tree before moving
server code.

## Survey refresh on 4 December 2026

The item 289 draft still has 120 server source files with inherent `Backend`
methods and 21 that name `salsa::`. The database keeps its tracked display
queries above the IDE providers at layer 7 rank 7. The layer 10 session can
own that database handle while item 286 prepares the lower `tcl-db`.
Browser and WASI hosts continue to reach the server through the transport
crate. The browser release failure from item 570 remains open.

The shared configuration utilities currently live in
`tcl-ide-workspace::config_ini`. The CLI and MCP use its global settings
reader, and the CLI adds the project layer through its policy host. The
LSP open and closed routes still have separate wrappers around dialect
selection. Move their policy into the shared `tcl-session` with the
existing precedence and keep editor-specific requests in the LSP host.

Item 480 supplies `FactView`. The pack loader and file-input query work in
item 484 is still planned, so the first session split preserves the
existing registry lookup and pack reload together.

## Implementation state on 4 December 2026

- `tcl-session` owns dialect precedence, the shared INI configuration
  stack and rename tier order. The LSP, CLI and MCP call the shared
  policy for their existing selections.
- `tcl-lsp-session` owns the client interface, source provider, open
  document map, edit order, workspace roots, readiness, index and package
  resolver, database state and tracked reads, global and per-folder analyser inputs and
  project membership, sidecar and registry epoch updates, published packs
  and watcher records,
  detached proposal input projection, workspace evidence publication,
  token convergence, environment notices, runtime and path and coordinate
  helpers. The server still joins live source publication with the editor
  and workspace index. The transport has no direct Salsa dependency or
  source reference after the tracked input and evidence moves.
- The session's editor configuration request keeps the existing timeout and
  warning. Its reload coalescer releases the leader after a failed pull and
  processes any queued notification. The worker also keeps applying queued
  settings after the initiating request stops waiting. The server still
  applies settings and refreshes affected document providers.
- The five handler crates now have production callers. Their extracted
  paths cover open-buffer state, incremental source edits, checked document paths and publication
  guards, workspace file discovery and scan
  windows, SpecTcl pack discovery, loading and overlay installation, report
  assembly, LSP rendering and coalesced diagnostic delivery, snapshot hover,
  and registry, BIG-IP, XC and document-view commands. The session owns the
  tracked source input updates, retirement, factory hover census and
  currency receipt. Navigation renders the
  result from the captured project inputs. The F5 adapter supplies
  configuration diagnostics and navigation ranges. The server still admits
  Studio sources, checks reload currency and publishes pack changes. Pack
  generation is pending item 484.

Native normal dependency counts from locked Cargo metadata for
`x86_64-unknown-linux-gnu` are below. The root package is excluded and
dependency package identities are deduplicated.

| Owner | Dependencies |
|---|---:|
| `tcl-session` | 46 |
| `tcl-lsp-session` | 110 |
| `tcl-lsp-documents` | 53 |
| `tcl-lsp-workspace` | 115 |
| `tcl-lsp-diagnostics` | 167 |
| `tcl-lsp-navigation` | 112 |
| `tcl-lsp-commands` | 152 |
| `tcl-lsp-server` | 461 |

The item 289 verification revision `1a63110b` had 454 dependencies
under the same command. The locked root Rust and LSP end-to-end path
checks passed, and the binary shard manifest matches Cargo metadata.
The compiler release issue in item 570 still affects browser and
release benchmark verification.

The follow-on moves remove the transport's direct Salsa dependency and its
remaining exception rows. The root, WASM and WASI lockfiles were updated
with Cargo. Host lockfile resolution and the Rust and LSP path and
partition checks passed. `cargo xtask crate-layer --write` regenerated
`deny.toml` with 357 classified crates, 318 bans and 48 exceptions. On
`144cd7f46`, workspace Clippy passed with all targets and warnings
denied, all 50 `make xtask-gates` checks passed, and the comparison found
zero new gate failures against `1a63110b`. The final generation check
left `deny.toml` unchanged. The host lockfile, Rust/LSP path, LSP test
partition and WASM C compiler checks also passed. The full integration
comparison below ran before these follow-on changes. The latest
integration and runtime host checks are in progress.

The session retains one pack publication sequence and watcher state. The
host supplies the pack payload type. Navigation's normal dependency tree
omits `tcl-spectcl`, and the session, diagnostics and navigation cones each
lose four package dependencies. Cargo updated the root and both host
lockfiles for this edge removal.

## Native verification on 4 December 2026

Workspace Clippy with all targets and warnings denied and all 50
`make xtask-gates` checks passed at `bcb0736c`. The generated crate-layer
bans cover 357 crates, 318 bans and 62 existing exceptions. The three native integration suites ran with the pinned Tclsh versions
8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, Jim, and the project's Tcl VM and
Rust runtime runners built at that revision. The core suite is named
`tcl-lsp-it` after item 289.

| Suite | Passed | Failed | Existing opt-in | New names vs. `1a63110b` | New names vs. `2e1941cd` |
|---|---:|---:|---:|---:|---:|
| `tcl-lsp-core-it` | 4222 | 1017 | 0 | 0 | 20 |
| `tcl-lsp-db-it` | 164 | 47 | 3 | 0 | 0 |
| `tcl-lsp-server-it` | 239 | 39 | 0 | 2 | 2 |

The 925 core conformance cases have the same failing names as
`1a63110b`. The 20 core names against the original base are already
tracked in items 566 and 574–581. The first separate run of the three
database opt-ins hit the container memory limit. The standard suite
completed all of its scheduled cases.

The server names new against `1a63110b` are
`navigation_public::workspace_symbol_caps_its_answer` (584) and
`preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`
(561). The cap test passed on rerun with the exact candidate binary.
Against `2e1941cd`, the cap timeout and
`documents_public::unrelated_file_rename_preserves_other_workspace_source_symbols`
(568) are new. Three original server failures did not recur.

The subsequent `work` merge includes the concurrent item 279 compiler
changes. The checks above ran before that merge. The final server split
and host verification remain open.

The separate database corpus test was rerun in its supported bounded
slices after the unbounded run hit the memory limit. In the exact
`bcb0736c` executable, the first six slices exposed a fresh/incremental
diagnostic difference on the Tcllib Clay fixture and a variable offset
assertion in the lexer. Item 585 records both failures and the remaining
base comparison. The normal integration counts above are unchanged.

`make lsp-server-wasm-test` built the browser release at `144cd7f46` and
verified the growable externref table. The supplied pack bytes and
shipped pack mounting checks passed. The browser run reports two
navigation failures, tracked in items 586 and 587. The package lookup
reaches a skipped directory in the recursive discovery path on both
source bases. The naming check still needs an exact base host run.

The separate `npm run test:web` run passed eleven assertions against
that browser release. Its definition and references requests for an
unopened sibling on `vscode-test-web:` timed out. Item 588 tracks both
public editor assertions. The Tcl and Jim autoload probe for item 586
is recorded in the plan.

Workspace Clippy with `--all-targets -- -D warnings` passed at
`ebb828fc8` after removing the session's direct loader edge. All 50
`make xtask-gates` checks passed. The comparison against `1a63110b`
reports zero new gate failures. The latest native integration comparison
and the WASI host check remain open.

The browser and WASI workflow now selects changes in the shared session,
LSP session and all five handler crates. The workflow case matches both
source and manifest changes for every new owner. Native archive path and
partition checks and the WASI build-profile check pass.

The native binary, browser worker and WASI driver now obtain their
protocol service and wire types from `tcl-lsp-server::service`. The same
production service serves the in-memory protocol integration tests.
Integration tests that only need LSP values use `ls-types`. The transport
is the sole direct `tower-lsp-server` dependency owner. The root, browser
and WASI lockfiles resolve the updated manifests.

The exact `bcb0736c` opt-in edit corpus passed 736 edit comparisons across
92 Tcllib files before a taint summary fixpoint assertion on the next
file, `control/no-op.tcl`. Item 590 records the interpreter result and
remaining base comparison.

The paired release benchmark selected the exact pre-split `1a63110b`
base and the `353ff6a9f` candidate. The baseline build stops at the
`SourceFunctionPhaseTrace` and `ir` configuration errors in item 570.
The outcome is the same when the benchmark accepts Cargo build warnings.
No request latency comparison is available for those revisions.
[Paired release run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47296526071)

The 925-case conformance partition at `ebb828fc8` completed with 480
passes and 445 failures. Its failing names match all three preceding
split proof revisions. Against `2e1941cd`, the same four cases remain
tracked in item 566. The subsequent diagnostic pipeline target
reported one new failing name against `bcb0736c`, recorded in item 591.

The warning-denying browser release at `353ff6a9f` grew the externref
table and accepted the host's supplied pack. The Node protocol run
reproduces items 586 and 587. The hosted VS Code web run reproduces the
two navigation timeouts in item 588 and reports two diagnostic failures
tracked in item 592.
[Hosted browser job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47294814888/job/144911703531)

WASI built the release at `353ff6a9f` with warnings denied and passed all
27 unit tests. The Wasmtime end-to-end run exercises the sealed module
and reaches the same opaque `puts` definition assertion as the browser.
Item 587 tracks the shared failure.
[WASI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47294814888/job/144911703542)

## Final transport custody checks on 4 December 2026

`cargo xtask crate-layer --write` at `59670f486` checked 357 crates,
318 generated bans and 48 exceptions. The output matched the checked-in
`deny.toml` byte for byte. All 50 `make xtask-gates` checks passed, and
the gate-name comparison against `1a63110b` found zero new failures.
Workspace Clippy with `--all-targets -- -D warnings` passed at the same
revision.
[Lint and gate run with the generated file](https://github.com/bitwisecook/tcl-lsp/actions/runs/47299989739)

The subsequent browser and WASI transport builds at `e4d1729e0` both
succeeded with warnings denied. The browser loaded the supplied pack and
all eight shipped packs. WASI passed all 27 unit tests, wrote a compiled
pack cache into the preopen and ran the non-tabulated host hook. Both
hosts reproduced the opaque-command definition failure in item 587.
The browser and web extension also reproduced items 586, 588 and 592.
[Final host build and runtime checks](https://github.com/bitwisecook/tcl-lsp/actions/runs/47296825686)

The item 259 edit probes rebuilt `tcl-lsp-server` and
`tcl-lsp-server-it` at `1a63110b`, and added `tcl-lsp-navigation` to
that set at `59670f486`. The warmed runs took 35.3 and 363.7 seconds
respectively on separate hosted runners. Item 594 tracks the timing.
[Commands and measurements](../../../build-test-cost/current-state.md#server-and-navigation-hover-edits)

The exact native run adds a pack-backed optimisation failure after the
pack diagnostic clears. Item 595 records the missing O129 rewrite and
the Tcl and Jim oracle result. The separate compiler-check database
opt-in reached 525 of 895 corpus files with no mismatches before a
bounded slice timeout. Item 596 records that timeout and the range left
for comparison.

## Completed native comparison on 4 December 2026

The three native suites completed at `ebb828fc8` using Tclsh 8.4.20,
8.5.19, 8.6.18, 9.0.4 and 9.1.0, Jim, and this revision's Tcl VM and
Rust runtime. Each `added/cleared` count compares failing test names.

| Suite | Passed | Failed | Inherited opt-ins | vs. `2e1941cd` | vs. `1a63110b` | vs. `bcb0736c` |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tcl-lsp-core-it` (now `tcl-lsp-it`) | 4222 | 1017 | 0 | 20/1 | 0/0 | 0/0 |
| `tcl-lsp-db-it` | 164 | 47 | 3 | 0/0 | 0/0 | 0/0 |
| `tcl-lsp-server-it` | 238 | 40 | 0 | 3/3 | 4/1 | 3/2 |

The server names added against `1a63110b` are
`diagnostic_pipeline_public::global_exclude_glob_filters_only_matching_documents_and_can_be_cleared`
(591), `documents_public::renaming_a_source_pair_drops_old_paths_from_public_symbols`
(593), `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`
(561) and
`spec_packs_public::syncing_a_workspace_pack_makes_an_open_document_analyzable`
(595). The three original-base additions are tracked in 568, 591 and
595. The rest of the original-base additions in the core suite are
recorded in 566 and 574–581, with the same names as the previous stage.

The isolated reruns at the same revision passed the diagnostic exclusion
and pack-backed constant-fold tests. The source-pair test again received
an empty initial workspace symbol result before sending the rename.
The comparison table retains the full-run outcomes. The inherited
compiler-check corpus opt-in also timed out in a five-file retry starting
at offset 525, as recorded in item 596.

## Handler custody follow-on on 4 December 2026

The documents crate issues and looks up the bounded document-transform
and source-context receipts. The transport still checks the retained
inputs and publishes the receipt under the current source transaction.
The diagnostics crate shapes complete, verified optimiser rewrite
groups for the wire. The transport supplies the document or proposal
source association. The navigation crate formats full, range and delta
semantic-token responses. The transport keeps the cache and source
publication transactions. The classifier manifests and WASM selection
include the concurrent compiler split's `tcl-binding` package.

The workspace crate builds and extends the package resolver, folds
document-local `auto_path` and module paths, and resolves configured
library paths in their existing order. The transport requests scans
and publishes the resulting resolver under its existing transaction.
The shared scan trace uses the same opt-in environment setting.

The commands crate maps the 39 execute-command names to typed routes and
supplies their advertised order. The transport forwards the typed routes
through the existing request and publication paths. The wire tests check
advertisement order and the null response for an unsupported name.

The diagnostics crate owns worker admission, per-document claims and
the trailing-edge debounce. The session checks whether captured cross-file
evidence can affect the next diagnostic result under the existing database
and file-map lock order. The transport still assembles the jobs and
coordinates publication and refreshes.

At `2a7f57ca4`, `cargo tree --locked -e normal --prefix none --format '{p}'`
counts the following unique dependencies after excluding each root package.

| Owner | Dependencies |
| --- | ---: |
| `tcl-session` | 46 |
| `tcl-lsp-session` | 111 |
| `tcl-lsp-documents` | 81 |
| `tcl-lsp-workspace` | 116 |
| `tcl-lsp-diagnostics` | 171 |
| `tcl-lsp-navigation` | 113 |
| `tcl-lsp-commands` | 153 |
| `tcl-lsp-server` | 462 |

The server depends on 235 `tcl-lib-*` crates through `tcl-catalogue`.
The catalogue's library crates alone exceed the original limit of 202.
Item 307 owns the library-image move.

The hosted `cargo xtask crate-layer --write` at `2a7f57ca4` classified
358 crates with 319 generated bans and 48 exceptions. Its complete output
replaced `deny.toml`. All Cargo manifests, locks and rank ledger files
match that revision. The same run found two stale package-discovery
references in the owner-resolution contract, which `0ee4c23a8` repointed
to the workspace crate. The other 49 gates passed.
[Generated rank artifact and gate run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47310233202)

The fresh and structure-only analysis cache now lives in the session. Its
keys retain the complete source, analyser and sidecar inputs, with the host
supplying the checked path admission and the concrete analysis result.
The source-byte budget, eviction order and publication lock order stay with
the same operations.

The workspace crate installs the index's source resolver, resolves source
and entry-point paths through the documents crate's URI projection, and
partitions watched-file batches. The transport registers watchers, admits
changed paths and publishes the resulting source transactions.

At `99d5c1c0`, workspace Clippy passed with `--all-targets -- -D warnings`.
`cargo xtask crate-layer --write` checked 358 crates, 319 generated bans and
48 exceptions and left `deny.toml` byte-identical. All 50 `make xtask-gates`
checks passed with zero added failures against `2e1941cd` and `1a63110b`.
The workspace handler's normal dependency count is now 117. The other
counts in the table are unchanged. The hosted gate job at the same revision
also passed workspace Clippy and all 50 gates and produced the same
`deny.toml`. [Hosted gate job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47318278767/job/144990842410)

The focused protocol run at `3a6a9811a` passed 29 handler cases and failed
the workspace-symbol case in item 597. The repeated selection at
`b36f0736e` passed all 30 handler cases. Command advertisement, unsupported
command responses and both diagnostics scheduling tests passed at both
revisions. [Earlier run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47311774998) · [Repeat](https://github.com/bitwisecook/tcl-lsp/actions/runs/47311943621)

The completed Core targets at `2a7f57ca4` and `3a6a9811a` each report
1,554 passes and the same 628 failing names as `ebb828fc8` in those targets.
Item 598 records the `core_units` abort that left both comparisons
incomplete. Two database cases needed the pinned Tcllib corpus in the
hosted setup. Provisioning now includes that corpus in all three native
suite jobs. The exact `99d5c1c0` suite comparison is running.

The complete hosted server suite at `3a6a9811a` passed 237 tests and
reported 41 failing names. Four were new against `2e1941cd` and five
against `1a63110b`. Items 561, 568, 593 and 595 already cover the
document outline, workspace symbol and pack reload cases. Item 601
records both new autoload definition failures and the Tclsh and Jim
results for the shared fixture. [Hosted server run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47311774998/job/144968680346)
Both autoload cases passed in the local native integration run at `99d5c1c0`.

The LSP session also owns the six dialect locks and the asynchronous
fallback and folder snapshots. The provider retains the same shared
handles and reads each lock in the same order. The shared `tcl-session`
policy still determines precedence. No manifest or rank row changed.

The session owns the lock-held updates of the published path, live source
and tombstone maps. The transport acquires the publication locks and
rechecks the documents crate's path admissions. The commands crate
validates Tk preview and compiler explorer inputs and renders exported INI
settings. The transport still checks the editor's open snapshot and
returns protocol errors. A native protocol test covers an uppercase
fingerprint against the editor's raw bytes and each validation refusal.

The native database integration targets at `99d5c1c0` completed with 164
passes and 47 failing names. The failing set matches `2e1941cd`, `1a63110b`
and `ebb828fc8` exactly. The three inherited corpus opt-ins are tracked in
items 585, 590 and 596. The hosted database run used the same pinned
interpreters and Tcllib corpus and produced the same counts and exact
failing names.
[Hosted database job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47318278767/job/144990842495)

The full local server integration comparison at `99d5c1c0` covered all 44
targets and recorded 240 passes and 38 failing names. Against `2e1941cd`,
`documents_public::unrelated_file_rename_preserves_other_workspace_source_symbols`
was added (568) and three failures cleared. Against `1a63110b`,
`documents_public::renaming_a_source_pair_drops_old_paths_from_public_symbols`
and `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`
were added (593 and 561) and one failure cleared. Against `ebb828fc8`,
the diagnostic exclusion and workspace pack optimisation cases passed, with
zero further failures. The local workspace-symbol case in item 597 passed.

The hosted native server run at the same revision recorded 236 passes and
42 failing names. Compared with the local result, both item 601 cases
failed again. The namespace-collision refusal and Tk workspace pack
diagnostic failures are items 604 and 605. The range/full semantic-token
failure also occurred at the pre-290 baseline. The paired file rename
case from item 593 passed on this hosted run.
[Hosted server job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47318278767/job/144990842412)

The complete hosted Core comparison at `99d5c1c0` recorded 4,222 passes and
1,017 failing names. The ordinary run hit item 598's stack overflow. A full
`core_units` retry with a 16 MiB stack supplied the completed results for
that target. The same overflow and retry outcome occurred locally. The
hosted comparison covers every Core target. Its failing names match
`1a63110b` and `ebb828fc8`, including the 20 additions and one clearance
already recorded against `2e1941cd`. After the hosted comparison completed,
the duplicate local conformance run was stopped to verify the staged changes.
[Hosted Core job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47318278767/job/144990842285)

Server handlers call the original registry lookups directly. The only
remaining catalogue call in the server source is the native executable's
installation of the shipped surfaces. The native normal tree at `479ca44d1`
contains 462 deduplicated dependencies. The catalogue edge supplies 238
exclusive dependencies, including 235 library packages. Removing just that
edge from the measured graph leaves 224 dependencies. The design then used
the earlier limit of 202.

The LSP session parses editor payloads and reads the shared INI grammar
through the host's source store. The server applies the resulting settings
under the existing publication and reload guards. The non-ASCII coverage
uses the session's public settings reader.

The diagnostics owner folds the three policy layers and derives the
production skip, disabled codes and effective configuration report from
the same policy builder. The host chooses the appropriate folder or session
layers before building each report.

Workspace discovery state in the session retains the cached Tcl
installations, configured library paths and whole-session scan budget.
The `getEffectiveConfig` command checks the default 2,000-file budget,
layered overrides and invalid settings through the LSP contract.

Ordinary document reads and closed workspace-symbol reads share the same
admitted-byte reader. The documents owner classifies absent paths and
constructs the closed snapshot with the actual saved bytes, decoding report
and normalised analysis text. Both callers recheck the selected path before
publishing a snapshot.

Both Explorer commands obtain their tracked source and resolved input from
the database session. They check the document revision and configuration
epoch before publishing the result. The native protocol test exercises
both commands against the original source and then sends the same requests
after an edit.

XC translation and unindexed semantic tokens use the session's existing
retained-source unit builder. It reads the registry attached to the
analysis and checks that the source and input still agree.

The diagnostics crate captures workspace command and BIG-IP configuration
sources, reads the selected saved bytes, and checks source revisions and
path admissions through the publication callback. The transport acquires
the query and publication guards and maps any path failure to the existing
protocol error. The earlier internal-test removal and the W156 replacement
are recorded in the [test review](../../ownership/tcl-lsp-server-registry-test-changes.md).
The staged move gives diagnostics 172 normal dependencies. Transport retains
462 because the documents crate was already in its tree.

Session startup constructs the tracked database and its initial analyser
configuration from the host's semantic-token highlighter and diagnostic
skip. The server's startup code passes the inputs through the session API.

Workspace state also owns the source rehoming gate shared by reconciliation,
index publication, and readers that resolve rehomed declarations.

The hosted protocol check at `99d5c1c0` passed all 30 protocol cases, both
command advertisement and refusal cases, two diagnostic scheduling cases,
and the focused workspace source-graph cases.
[Hosted protocol job](https://github.com/bitwisecook/tcl-lsp/actions/runs/47318278767/job/144990841949)

The catalogue dependency in the transport manifest is scoped to the native
entry point. Both Wasm hosts still install the catalogue explicitly. Locked
normal-mode Cargo dependency trees over the combined tree with item 254
show 463 native dependencies, 238 for `wasm32-unknown-unknown`, and 231 for
`wasm32-wasip1`, excluding the transport package. The target-specific edge
removes 238 dependencies on each Wasm target and produces the same native
dependency set.

The session now checks source completeness and owns incomplete-source
recovery, including the cache and the two worker passes. Push, direct
and proposal diagnostics supply the same configured provider snapshot.
The recovery path requests that snapshot only when package requirements
need it.

The documents crate now owns the configured package-provider capture,
inventory cache and proposal receipts. The host passes its folder dialect
projection and closed-file resolver as function pointers. This preserves
the BIG-IP basename rule and the capture's lock order. Shared inventory
and refusal types live in the session with their recovery consumer.

Navigation resolves definition and reference locations from captured
original source views. The transport retains source admission, fallback
and the final source and index checks before it returns locations. It
supplies the partial definition groups lazily, preserving the original
order of checks.

On 4 December 2026, workspace Clippy passed with warnings denied at
`e71623e9d`, and all 50 `make xtask-gates` checks passed with no newly
failing gates. The crate-layer generator left `deny.toml` byte-identical
with 359 crates, 320 generated bans and 48 exceptions. The checkpoint
is on `work`. Its native integration comparison uses pinned Tclsh and
Jim plus both runtimes built from the checkpoint.

The hosted `e71623e9d` gate check also passed all 50 gates and produced the
same `deny.toml`. The database suite completed with 164 passes and 47
failing names, identical to `2e1941cd`, `1a63110b` and both earlier 290
checkpoints. All three previously ignored cases retained their status.
Core completed with 4,223 passes and 1,017 failing names, identical to
`1a63110b` and both prior 290 checkpoints. The ordinary `core_units` stack
overflowed as in item 598. The complete 16 MiB retry ran the entire target.
Against `2e1941cd`, the added 20 failures and one clearance agree with the
earlier comparison.
The hosted server suite completed with 243 passes and 37 failing names.
Against `2e1941cd` it adds the workspace autoload shadowing case in item 601
and clears four names. Against `1a63110b` it adds that case and the existing
pack configuration member case in items 556 and 561, and clears two names.
Its failing set adds nothing against the preceding hosted `99d5c1c0` run and
clears five names, including the cases in items 604 and 605. The hosted
protocol check passed 37 cases and the focused advertisement, refusal,
scheduling and workspace graph checks.
[Hosted verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47342708606)

The workspace crate now constructs and updates the external SpecTcl and
pack-extension watchers. The host provides the current capability and
canonical URI adapter under the existing reload guard. The session owns
the 50 ms semantic-token refresh scheduler, duplicate refresh suppression
and per-URI convergence claims. The server still computes token data and
checks whether the result can be published.

The documents crate captures file-rename input epochs and holds the
analyser, class-factory and document guards while the host checks and applies
the current source and index. On contention it waits for the contested lock
alone and yields before retrying. Conditional variable rename uses the same
guards. The diagnostics crate now issues result IDs and formats document and
workspace pull responses. The host supplies the current reports with the
version taken from the retained source.

Navigation computes folding and outlines from sources admitted by the host,
and renders completion, hover, signature help, and selection ranges. The
documents still pass through the existing database and direct-analysis
fallbacks. The four moved renderer tests exercise the navigation crate's
public responses. Cargo regenerated the three lockfiles. The locked target
trees at `4308c67fd` retain 463 native, 238 browser and 231 WASI transport
dependencies. The native navigation crate has 177 dependencies and omits
the SpecTcl loader.

The session also clamps UTF-16 request positions for completion, navigation
and code actions. The commands crate owns diagnostic minimisation, including
the original analyser check and reduction budget. The host still admits the
document and schedules the worker.

Workspace now admits Studio lease requests and owns the saved-source
snapshot, retirement and confirmation. The host still orders the reload and
diagnostic reschedule between the request and its reply. The session owns the
live publication gate, progress notification, invalidation generations and
fair wait cancellation. Source publication retains the same commit lock order,
and navigation and rename still hold URI generations through final publication.

On 4 December 2026, `e99209473` passed workspace Clippy with `--all-targets`
and warnings denied, and all 50 `make xtask-gates` checks. Crate-layer
regeneration was byte-identical with 359 crates, 320 bans and 48 exceptions.
The `c18f0d845` checkpoint on `work` has the same source and lockfiles, and
its hosted run also passed all 50 gates and produced the same `deny.toml`.
The hosted Core suite recorded 4,223 passes and 1,017 failing names after
the full Core unit target reran with a 16 MiB thread stack, as in item 598.
The hosted database suite recorded 164 passes, 47 failing names and three
existing ignores. Both failing-name sets match the immediate
`1a63110b` base and the preceding `e71623e9d` checkpoint exactly.
Core has the same 20 earlier tracked additions and one clearance against
`2e1941cd`. The Server suite recorded 240 passes and 40 failing names.
Against `2e1941cd` it adds four failing names and clears four. Against
`1a63110b` it adds five and clears two. The additions are tracked in items
593, 601, 615 and 616. The isolated protocol run passed all 38 cases. Its
separate token unit target had an uninstalled command-surface fixture.
[Native verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47352434341)

The browser passed the release build with warnings denied. The Node
protocol test reproduced items 586 and 587, and the web extension smoke
test reproduced items 588 and 592. The browser still served semantic
tokens and restarted successfully. WASI passed all 27 unit tests and its
12 exit-with-EOF checks. Its protocol test reproduced item 587 after
passing diagnostics, source-backed navigation and semantic tokens.
[Host verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47352434382)

The session now supplies tracked call-site and class-factory evidence as
owned values for uncached analysis. Namespace exports remain tied to the
same workspace index generation and the request receives its snapshot after
the index lock is released.

The commands crate applies the requested minify tier, filters optimiser
rewrites through the resolved policy, and translates unminify errors. It
renders the existing JSON fields with the original byte lengths and UTF-16
coordinates. The host still selects the source and issues transform receipts.

Diagnostics owns closed-file badge generations, recency and eviction. The
host holds the document snapshot when it retires a cached report or enqueues
an empty publication. Reopened documents keep their reports during eviction.
The two retention tests exercise the public diagnostics API and the stale-run
test checks the server publisher's acknowledgement.

Navigation projects code actions and their request diagnostics into LSP
responses. It preserves the requested kind filter, versioned edits, source
receipts and command arguments. The host still checks the source and
workspace currency before returning the response. The three moved command
argument tests exercise the published projection. Workspace also projects
the loaded SpecTcl pack summary and extension advertisements from one
snapshot. The existing `claimed_extensions` protocol checks cover editor
language selection, the Tcl fallback and pack removal.

Navigation also plans actions in request order from the admitted document,
the report shown by diagnostics, the workspace export snapshot and the
configured dialect. The host still builds the report and schedules the
worker. Locked Cargo trees at `abf2a8d57` give the deduplicated normal
dependency counts below, excluding each root package.

| Owner | Native | Browser | WASI |
|---|---:|---:|---:|
| `tcl-session` | 46 | 46 | 47 |
| `tcl-lsp-session` | 113 | 127 | 116 |
| `tcl-lsp-documents` | 114 | 128 | 117 |
| `tcl-lsp-workspace` | 119 | 133 | 122 |
| `tcl-lsp-diagnostics` | 174 | 188 | 177 |
| `tcl-lsp-navigation` | 178 | 192 | 181 |
| `tcl-lsp-commands` | 158 | 169 | 160 |
| `tcl-lsp-server` | 463 | 238 | 231 |

On 4 December 2026 the owner approved revising the native dependency
limit from 202 while retaining the shipped catalogue. The initial revised
maximum was the measured 463 at `45e10c0a` on `x86_64-unknown-linux-gnu`, deduplicating
normal dependencies from locked Cargo and excluding the root package.
The browser and WASI counts remain recorded separately. The conditional
catalogue migration remains item 307.

The immediate base still cannot build in release mode, so an additional same-runner
release benchmark compares the original base `2e1941cd` with `33d777c79`
across the earlier items as well.
The small Linux run stopped because the original release build emits an
unused import warning under the benchmark's warning-denying toolchain
setup.
[Paired release run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47357368059)

The rerun compares the original base with `917a50db` and allows build
warnings for both historical release binaries.
[Paired release rerun](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172)

The Linux small and full-corpus runners lost contact during the paired
build and measurement step. The Linux medium job exited with status 143.
All three ended before uploading measurement files. The macOS jobs failed
and uploaded benchmark artifacts. The recovered archives show both
release binaries built for all three scopes. The first baseline trial
hit its 1,800-second deadline at go-to-definition on small and at
folding-range on medium. On full, the baseline wrote a result with a
failed workspace scan. Process-group cleanup returned EPERM after the
first baseline trial in all three jobs. The harness therefore stopped
before measuring a candidate trial.
[Linux full](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408041)
· [Linux medium](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408867)
· [Linux small](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408682)
· [macOS small](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408619)
· [macOS medium](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408752)
· [macOS full](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361066172/job/145138408779)

Workspace also checks the settled pack generation's configured sources,
Studio snapshot and installed overlays, and builds the report from inputs
that still match the source store. The host retains its lock order and the
database generation check. The catalogue-callers ledger now follows the
pack extension projection to the workspace. The workspace also resolves
commands from the installed pack snapshot for navigation, diagnostics and
execute-command callers. The empty pack set uses the same default registry
cache as the tracked query. Per-pack tracked facts still depend on item 484.

Documents owns the fresh-analysis driver and its path receipt, including
ordinary, controlled, read-only, source-point and conditional-region analysis.
The session captures the analyser configuration and tracked project inputs.
The host schedules workers, retries interrupted analysis and checks currency
before cache or index publication.
The isolated semantic-token refresh test now installs shipped command
surfaces before opening its document. Its previous hosted run stopped at
the registry's missing-surface error. The delta-baseline assertions remain.

On 4 December 2026, `917a50db` passed workspace Clippy with
`--all-targets -- -D warnings` and all 50 `make xtask-gates` checks.
Crate-layer regeneration was byte-identical with 359 crates, 320 bans
and 48 exceptions. The 669 owner-resolution rows resolve, including the
fresh-analysis seed's new owner and its original reference consumer.
[Native verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47361041560)

Documents commits admitted disk batches to the tracked source maps,
project membership and workspace index while the source store still
authenticates their paths. The transport keeps the lock order,
classifies open documents and retries contended publications. An invalid
path receipt is returned as an error before the batch can change the
index. The watched-file, file-rename and closed-provider protocol cases
exercise the resulting publication.

The documents crate also commits live source inputs and project
membership. The host still acquires the live write set in the same
order, and its derived-state callback runs after the database write
under the original path lease. The mutation keeps edited orphan buffers
out of the project while the callback publishes the document's readiness.

Documents owns the retained library source and its open-buffer currency
check. Navigation and workspace callers still capture the generation
before their worker runs and check it before publishing the answer.

Navigation projects logical call hierarchy advice and issues source-bound
receipts against the host's retained document inventory. The same lease
guards the index and the receipt registry. Missing currency withholds
the response and the prepare, incoming and outgoing projections retain
the existing URI, range and order.

Diagnostics computes W120 package availability and carries W120 and W123
source-graph inheritance. Both push and pull await the host's package
resolver only when the report needs it. Folder selection, index locking and
publication stay in the host. Existing protocol cases now cover the three
private refinement checks: unknown packages preserve unrelated W120s,
load order controls availability above and below `source`, and a procedure
defined above `source` can use the package when invoked after the file loads.
Tclsh 8.4 through 9.1 and Jim agree that a package is unavailable before the
provider script runs and available after it. An unrelated missing package
leaves that result unchanged.

The LSP session captures the tracked database, source handles and project
membership under one snapshot. It computes pending cross-file call-site
evidence under that snapshot, including how literal `source` targets bound
the project scope. The live worker and proposal provider share the capture.
The transport retains the rehoming and publication gates and schedules the
read and the diagnostic refresh. An interrupted read discards its pending
batch, and publication still requires the captured database revision.
The memo inventory records the borrowed project input lock at the
session's capture function. Live and proposal callers supply that lock
from the existing `EvidenceHandles`.
Across Tclsh 8.4 through 9.1 and Jim, callers in separate source files
produce `1` for `prod` and `2` for `dev`. A callback from a sourced file
raises an unknown-command error before its procedure is defined and
returns `2` when the procedure is defined first.

Locked Cargo at `5be2ed4d` gives the following normal dependency counts.
Each column uses the manifest for that host, deduplicates package identities
and excludes the package whose dependencies are counted. Workspace feature
unification accounts for the change from the earlier browser and WASI
counts measured from the root workspace.

| Owner | Native | Browser | WASI |
|---|---:|---:|---:|
| `tcl-session` | 46 | 75 | 61 |
| `tcl-lsp-session` | 113 | 138 | 124 |
| `tcl-lsp-documents` | 114 | 139 | 125 |
| `tcl-lsp-workspace` | 119 | 153 | 138 |
| `tcl-lsp-diagnostics` | 179 | 206 | 191 |
| `tcl-lsp-navigation` | 178 | 196 | 182 |
| `tcl-lsp-commands` | 158 | 181 | 167 |
| `tcl-lsp-server` | 463 | 238 | 231 |

All three graphs place the direct Tower dependency in the transport, the
direct Salsa dependency in the session among the seven owners, and the
five domain-tool dependencies in commands. The native transport stays at
the approved 463 with the shipped catalogue.

On 4 December 2026, exact revision `31ff956e` passed workspace Clippy with
`--all-targets -- -D warnings` and all 50 `make xtask-gates` checks. The
rank generator matched the committed policy, owner resolution checked 669
rows, and the memo gate checked 293 inventoried sites. The clean rebuild
of the native semantic-token refresh regression passed, including the
retained `semanticTokens/full/delta` baseline.
[Native verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582986)
· [Browser and WASI verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582989)

The local native comparison at `31ff956e` found that the first diagnostic
pull after reopening a document returned W211 and W112 after the client
disabled diagnostics. The test passed in both base inventories. Item 617
tracks the public settings and reopen sequence.

The documents target saw an empty workspace symbol response before any
rename in three cases. Items 568 and 593 cover the unrelated-source and
paired-source cases. Item 618 tracks the single-file case against
`1a63110b`. All five Tclsh releases and Jim list `helper` after
evaluating its procedure definition.

The browser fixture at `31ff956e` also ran against the checksum-verified
`144cd7f46` release binary. Explicit `libraryPaths` kept the workspace scan
at two files and returned `file:///ws/tmp/mypkg/impl.tcl` for the autoload
request. The run passed the supplied and shipped pack checks and reached
the opaque `puts` naming failure in item 587.

The hosted `31ff956e` browser release reproduced all those results on the
matching binary. It ran the supplied SpecTcl hook before and after an
edit and primed all eight shipped packs without notices. It confirmed
autoload through the configured path and then reached item 587. The
VS Code web run passed activation, document tokens and restart. Its
two diagnostic and two cross-file checks reproduce items 592 and 588.
[Browser and editor archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582989/artifacts/15871331681)

On 4 December 2026, exact revision `45e10c0a` passed workspace Clippy
with `--all-targets -- -D warnings` and all 50 `make xtask-gates` checks.
The generated rank policy matches the committed file byte for byte.

The full native suites at `4617a1e1` returned 4,223 pass and 1,017 fail for
Core, 164 pass, 47 fail and 3 existing ignores for DB, and 240 pass and
40 fail for Server. The Core and DB failing names match the immediate
base `1a63110b`. DB also matches the original base `2e1941cd`, while
Core has the same 20 additions and one removal as item 289. The Server
suite adds three failing names against the original base and four against the
immediate base. Items 556/561, 601 and 605 already track the four names
new to the immediate base. Core's full inventory includes the unit
target rerun with a 16 MiB stack after the default run hit item 598.
The run also passed 38 protocol cases, both public badge-retention
cases, the closed-report acknowledgement case and both source transform
cases. [Native verification](https://github.com/bitwisecook/tcl-lsp/actions/runs/47356061181)

Excluding Rust paths with `test` in a file or directory name, the server
drops from 67,869 lines at `1a63110b` to 52,283 at `31ff956e`. The
number of source paths with inherent `Backend` methods drops from 120 to
115. Additional handler transactions remain in the server. Locked Cargo
still reports 463 native, 238 browser and 231 WASI normal transport
dependencies after the logical hierarchy and W120 moves.

After merging item 255, `2b32f8bf` adds `tcl-analysis` to each of the seven
LSP owners. The native transport dependency limit is the measured 464
with the shipped catalogue. The merged graph has 239 browser and 232 WASI
transport dependencies. Locked Cargo, using each host's manifest, reports:

| Owner | Native | Browser | WASI |
|---|---:|---:|---:|
| `tcl-session` | 46 | 75 | 61 |
| `tcl-lsp-session` | 114 | 139 | 125 |
| `tcl-lsp-documents` | 115 | 140 | 126 |
| `tcl-lsp-workspace` | 120 | 154 | 139 |
| `tcl-lsp-diagnostics` | 180 | 207 | 192 |
| `tcl-lsp-navigation` | 179 | 197 | 183 |
| `tcl-lsp-commands` | 159 | 182 | 168 |
| `tcl-lsp-server` | 464 | 239 | 232 |

On 4 December 2026, the hosted item 255 merge at `26b0e1ca` passed
`make xtask-gates` and reproduced the generated deny policy byte for byte.
Workspace Clippy reported two functions over the line limit in the
foundation-owner and registry-axes checks. Revision `3208ef7f` moved the
analysis owners into a constant and separated the literal-parser scan
from the payload checks. [Merge gate run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282771/job/145199137416)
· [Verification of the two fixes](https://github.com/bitwisecook/tcl-lsp/actions/runs/47391243111)

The browser and WASI releases at `26b0e1ca` stopped at an unused
`tcl-analysis` logging macro with build warnings denied. Revision
`269b88e5` gives the macro the same debug-only
condition as its sole caller. An isolated `wasm32-unknown-unknown`
compiler check with warnings denied reproduced the error before the
fix and passed afterward. [Merge browser build](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282934/job/145228534695)
· [Merge WASI build](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282934/job/145228534718)
· [Browser and WASI rerun](https://github.com/bitwisecook/tcl-lsp/actions/runs/47390797227)

The complete hosted Database archives at `31ff956e` and `26b0e1ca`
each have 164 passing cases, 47 failures and three existing opt-ins.
The 47 failing names match both `2e1941cd` and `1a63110b` exactly. The
local `31ff956e` run also exposed item 567's intermittent pack lookup.
[Pre-merge Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582986/artifacts/15867559156)
· [Post-merge Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282771/artifacts/15869935626)

Both hosted Core archives report 4,223 passing and 1,017 failing cases
after replaying the entire `core_units` target with a 16 MiB stack
following item 598. The failing names match `1a63110b`, with the same
20 additions and one removal against `2e1941cd` as item 289.
[Pre-merge Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582986/artifacts/15872611622)
· [Post-merge Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282771/artifacts/15871782805)

Hosted `3208ef7f` passed workspace Clippy and all 50 xtask gates. The
regenerated deny policy matches the committed file by SHA-256. The
`31ff956e` focused protocol run passed the 38 primary cases and all
12 semantic-token cases. Its separate composed-source, callback
diagnostics and pack-extension checks fail as recorded in items 619–621.
The exact pre-split results for those three focused checks are open.
[Corrected gate run](https://github.com/bitwisecook/tcl-lsp/actions/runs/47391243111/job/145244889286)
· [Focused protocol archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582986/artifacts/15872253099)

## Exact native and host results on 4 December 2026

All 58 local test batches finished at `31ff956e`, including doctests.
The Core target needed the full 16 MiB stack rerun under item 598.
The comparisons use complete failing test names.

| Suite | Passed | Failed | Existing opt-ins | Changes vs. `1a63110b` | Changes vs. `2e1941cd` |
|---|---:|---:|---:|---:|---:|
| `tcl-lsp-it` | 4,223 | 1,017 | 0 | 0 added, 0 cleared | 20 added, 1 cleared |
| `tcl-lsp-db-it` | 163 | 48 | 3 | 1 added, 0 cleared | 1 added, 0 cleared |
| `tcl-lsp-server-it` | 240 | 40 | 0 | 4 added, 1 cleared | 2 added, 2 cleared |

The Database addition was the pack restoration case in item 567.
The exact hosted Database run at `3208ef7f` also matches the 47 failing
names in both bases. Server items 556/561, 593, 617 and 618 cover the
immediate-base additions. Items 568 and 617 cover the original-base
additions. Items 566 and 574–581 cover the Core additions already present
at `1a63110b`.
[Latest Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47391243111/artifacts/15872673990)

The hosted Server suite at `31ff956e` finished with 239 passing cases
and 41 failing cases. Against `1a63110b` it adds six and clears two,
and against `2e1941cd` it adds four and clears three. Items 601, 616
and 628 cover the three names that also differ from the same-revision
local run. [Hosted Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582986/artifacts/15873881703)

At `26b0e1ca`, the hosted Server suite also finished at 239 passing and
41 failing cases. It adds five names and clears one against `1a63110b`,
and adds three and clears two against `2e1941cd`. Items 556/561, 593, 601
and 629 cover all additions. The focused protocol archive reproduces
the three findings in items 619–621. At `3208ef7f`, Core retains its
4,223 passing cases and the same 1,017 failing names.
[Post-merge Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282771/artifacts/15876877790)
· [Post-merge protocol archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47378282771/artifacts/15871554195)
· [Corrected Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47391243111/artifacts/15875751883)

At `3208ef7f`, the Server suite passed 242 cases and failed 38.
It adds three failing names and clears two against `1a63110b`, and
adds two and clears four against `2e1941cd`. Items 556/561, 601 and 605
cover the additions across the two bases.
[Corrected Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47391243111/artifacts/15877974135)

The exact `31ff956e` WASI release passed 27 unit cases and all 12
exit-with-EOF repetitions. The framed session loaded the supplied
SpecTcl hook, answered the edited buffer and reached item 587.
The post-merge `269b88e5` browser release builds with warnings denied and
passes the hook, eight shipped packs and the autoload assertion. Its
editor run passed both diagnostics checks and reproduced the two
cross-file timeouts in item 588.
[WASI archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47376582989/artifacts/15872746310)
· [Post-merge browser archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47390797227/artifacts/15873055855)

The warning-denying `269b88e5` WASI release also built, passed all 27
unit cases and 12 exit-with-EOF repetitions, and reached the same item
587 assertion after the warm SpecTcl hook answered the edit.
[Post-merge WASI archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47390797227/artifacts/15877190236)

## Document database custody follow-on on 4 December 2026

The disk and live document paths acquire the same guards in the same
order. Session takes the source and project writes under those guards,
while Documents keeps path admission and derived index publication
within the same lease.

Session also copies configured provider settings and indexed source
evidence under the existing configuration, path, database and source
lock sequence. Documents use the source receipt to check the admitted
path and retain the inventory. Proposals pass their existing database and
source-file guards to the session's currency check.

The three Cargo lockfiles lose the Documents-to-Database edge. Locked
Cargo still counts 464 native, 239 browser and 232 WASI normal transport
dependencies. The transport retains direct access to the database
handles. The focused verification covers document publication, proposal
currency and package lookups, and repeats the full native comparisons.

At `413634392`, local and hosted regeneration produced the committed
dependency policy byte for byte with 360 crates, 321 bans and 48
exceptions. The hosted `make xtask-gates` run passed 48 of 50 checks.
Both failures came from the concurrent TclOO change `67fefb3b5`. The
walker ledger dropped the stale `resolve_super_name` row. Item 639
tracks the remaining `owner-resolution` failure in the compiler.
Workspace Clippy found an orphaned doc comment and four missing
`#[must_use]` attributes in the concurrent value-transfer move.
`edec13866` fixes those five warnings. At `49aba2910`, local and
hosted gate reruns both passed 49 of 50 checks. Only item 639 remains.
Clippy next reported the default map hasher in the session's retained
provider check. `6c09920ec` generalises that check over the hasher.
[Initial gate archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407228786/artifacts/15880821404)
· [Gate rerun archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47409500265/artifacts/15881093447)

The hosted Database suite at `413634392` passed 164 cases, failed 47
and reported the three inherited opt-ins. The 47 failing names are
identical at `1a63110b` and `2e1941cd`.
[Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407228786/artifacts/15881863040)

The hosted Core suite at the same revision passed 4,230 cases and failed
1,017. The ordinary `core_units` process hit the stack abort in item 598.
Its complete same-revision 16 MiB stack run supplies this inventory.
The failing names match `1a63110b` exactly. Against `2e1941cd` there
are 20 additions covered by items 566 and 574–581, and one cleared name.
[Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407228786/artifacts/15884090532)

The hosted Server suite at `413634392` passed 238 cases and failed 42.
It adds six failing names and clears one against `1a63110b`, and adds
five and clears three against `2e1941cd`. Items 556/561, 595, 597, 601,
616 and 640 cover the additions. At this revision the SpecTcl reload
case stopped at the earlier diagnostic pull, where it still saw W123.
[Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407228786/artifacts/15884164082)

The focused protocol check at `413634392` reproduced items 619–621
and the range-token comparison that also fails at both bases. Its
source publication, diagnostics delivery, command routing and package
availability checks passed.
[Focused protocol archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407228786/artifacts/15885550884)

The browser release at `413634392` built successfully. It loaded
all eight shipped packs, ran the supplied hook before and after
the edit, and found the auto-loaded implementation. Its protocol run
then reached item 587. The editor run reproduced the two cross-file
checks in item 588 and the two diagnostics checks in item 592.
[Browser archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407229062/artifacts/15883536208)

The WASI release at `413634392` passed all 27 unit cases and 12
exit-with-EOF repetitions. Both lifecycle module checksums matched
before and after the run. The supplied hook answered the edited
buffer, and the protocol run reached the same item 587 failure.
[WASI archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47407229062/artifacts/15883841789)

## Document-local provider requests on 4 December 2026

At `ecbc505ee`, Documents owns the live revision wait, admitted
snapshot and saved-byte read. It subscribes to publication progress
before reading the document map and continues to use the readiness
tier chosen by the provider. Session owns the permit that the
transport scopes around ordinary requests, so a waiting document
request gives up and then reacquires its permit.

The transport routes selection ranges and linked editing to
Navigation, which owns the feature check, analysis request and
protocol result. The host supplies scoped settings, a local snapshot
and analysis for that snapshot. Selection ranges keep one result per
requested position, including a zero-width result for an empty chain.
Linked editing keeps the original command rename admission check.
The native verification covers both requests and transport admission.
The first build reported the shared read's missing `Send + Sync`
bounds and the moved navigation crate's trait recursion limit.
`4294c1427` restores those compile requirements.

Navigation also uses the shared document request services and the
session's tracked queries to handle folding ranges and document
symbols. It preserves the BIG-IP worker, the declaration outline
selected by the current registry and the direct fallback when a
Tcl memo is unavailable.

## Folder settings and pack diagnostic custody on 4 December 2026

`tcl-session` owns feature defaults, aliases and overlays.
`tcl-lsp-session` owns the LSP settings state, parses folder settings
and resolves the effective feature switches. Folder settings retain
their current order and diagnostic configuration retains its three
unmerged layers. The transport still applies editor and workspace
changes and invalidates cached analyser inputs after the update.

Diagnostics owns the standing SpecTcl notice batch, its rendering
and source checks. A reload keeps its existing loader receipt and
the report still checks the installed registry, then retains the
publication guard through enqueue. Two integration cases exercise
the former range assertions through this publication boundary with
UTF-16, CRLF and lone CR input.

At `17c0ff9a0`, the three locked dependency views still count 464
native, 239 browser and 232 WASI dependencies after the three normal
handler edges. The folder grammar ledger follows the moved code.
The transport still owns source admission and several shared
transactions. The non-test-named server Rust paths total 51,087
lines, with 115 paths containing inherent `Backend` methods.

## Workspace scan candidate custody on 4 December 2026

Workspace dispatches each scan candidate using the captured settings
and source admission. It holds the candidate's semaphore permit
through the blocking read and analysis, normalises line endings
through the existing lexer helper, and distinguishes confirmed
absence from incomplete coverage. It also converts admitted
analysis into the row used by publication. The host still captures
the discovery inputs and guards final publication and scan readiness.
The moved scan uses the existing lexer dependency already present
in each host's normal dependency tree.

At `63684b81c`, the hosted rank generator accepted the graph. The
gate run passed 49 of 50 checks, with the same compiler failure in
item 639. The Database suite again finished with 164 passed, 47
failed and three existing opt-ins. Both base failing-name sets
match exactly.
[Gate archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15884557378)
· [Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15885641079)

## Diagnostic query custody on 4 December 2026

Session takes each tracked base, callback and compiler diagnostic
snapshot immediately before handing it to a worker. Its typed result
preserves read cancellation, unavailable compiler input and worker
failure. The server still schedules dependent passes, applies the
untracked base fallback and decides when to retry. The compiler
worker reports recorded overlay misses through the host, using a
diagnostics renderer checked through its public API.

At `d154a7a3c`, the focused local run passed all 15 cases across the
feature switches, folder settings, pack notice publication and
workspace scan suites. The locked layer generator reproduced the
committed dependency policy byte for byte.

## Local release measurements on 4 December 2026

The same Linux runner built the release profile at `01330b1e` and at
the immediate pre-split `1a63110b` with only the existing compiler import
fixes from item 570 applied locally (`610b8b59`, `6125098e`, `964e9505`).
The local baseline commit is `c598bd68`. Builds took 1,217.5 and 1,278.2
seconds respectively for baseline and candidate. The 113-file pinned
corpus ran all three pairs. All six scans timed out, the servers
disconnected and navigation yielded no usable response samples. The
16 GiB cgroup's out-of-memory kill count rose from four to eight
between the first completed pair and the end of the corpus run.

`scripts/perf/split_baseline.py` then ran both binaries on the small
and source-linked synthetic workspaces, with each execution order once.
Each small-workspace request row below accepted all 20 samples on each
side in both orders. Ranges are the two run medians in milliseconds.

| Small workspace request | Pre-split | Item 290 candidate |
|---|---:|---:|
| Warm definition | 6.98–7.06 | 7.20–7.48 |
| References | 40.46–42.99 | 43.27–43.77 |
| Definition after edit and readiness | 144.10–153.41 | 156.62–159.21 |
| Formatting | 1.78–2.26 | 1.64–1.96 |

Definitions returned one result and references returned two in every
accepted sample. The source-linked workspace yielded zero accepted
definition, reference and after-edit samples on both sides. The
source-linked formatting medians changed direction across the two
orders. Item 638 tracks the repeated increase in the small after-edit
median. These measurements precede the document database custody
follow-on.

## Cross-file command diagnostics on 4 December 2026

Session checks the retained Logical reporting context. Navigation owns the
per-invocation selection over the host's current workspace index read.
Workspace's settled source candidates carry the command-header read horizon
and arity ranges.
Diagnostics owns cross-file arity reports (E002, E003 and E005) and W123
refinement with workspace and package evidence. The push and pull paths
call the same checks. The host continues to check the source candidates
and header evidence at publication under its existing guards. The move
uses the existing Diagnostics-to-Workspace dependency.

## Source-bound document analysis on 4 December 2026

Session pairs a tracked live file and its original path receipt under the
file map lock. Documents validates the URI and selects the open-buffer
receipt, the tracked receipt or the just-captured path in that order. It
checks the retained path and analyser settings before using tracked analysis.
It runs the fresh fallback with the existing transport progress tickets,
sidecar revision and configuration checks, and stops publication when the
transport stops. The server maps the same path and worker refusals to its
existing response errors. The Documents manifest still uses Session for
tracked reads.

## Pull diagnostic request policy on 4 December 2026

Diagnostics owns document and workspace pull handling, including cache
reborrowing, the one pending-write recovery, the one stale-admission
retry and the unchanged-report comparison. The host supplies the
participant set, produces the source-bound report and admits reports
under the existing publication locks. The response retains its
source version, result ID and existing structured unavailability reason.

## Concurrent optimiser gate comparison on 4 December 2026

At `c18b90a69`, workspace Clippy completed with all targets and warnings
denied. The generated crate-layer block reproduced byte for byte.
The gate run also found `file-sizes` newly failing on the concurrent
compiler change `00bc1c3be`. The optimiser module grew from 1,883 to 2,080
lines. Item 643 tracks the split separately because compiler source edits
belong to that session. The full paired run at the concurrent parent
`b0cf4d041` reproduced both the owner-resolution and file-sizes failures.
Its compiler sources are byte-identical at the two reported paths. The
LSP handler checkpoint introduced no additional failing gate against
that parent.

## Whole-document and range formatting on 4 December 2026

Navigation serves both requests. It receives the admitted snapshot as
original text and normalised analysis input, resolves the formatter
settings after analysis through the host, and preserves null for an
empty edit set. A protocol regression test checks original lone-CR
terminators and the full and selected edit ranges. The same requests
returned the expected byte-for-byte edits at the pre-290 release
baseline. Tclsh 8.4–9.1 print `done` and `hi` when they source the
original, whole-formatted, or range-formatted fixture. Jim reads the
lone-CR script as one physical line and reports the same `proc` usage
error for all three. Format-on-save retains its separate document
handler and existing opt-in.

## Editor settings ownership on 4 December 2026

Session applies and resolves the formatting section, formatter and
source-style widths, and built-in signature-help exclusions. It keeps
the existing longest-folder lookup and global fallback for each field.
The signature exclusion fallback uses only the global and editor layers.
The transport still mirrors analyser settings to its database and
orchestrates editor settings reloads.

## Native comparison at `63684b81c` on 4 December 2026

The pinned native matrix produced the following complete inventories.
The Core comparison uses the 16 MiB stack retry for `core_units` after
the ordinary target overflowed (item 598).

| Suite | Passed | Failed | Ignored | Added vs. `1a63110b` | Cleared vs. `1a63110b` | Added vs. `2e1941cd` | Cleared vs. `2e1941cd` |
|---|---:|---:|---:|---:|---:|---:|---:|
| Core | 4,230 | 1,017 | 0 | 0 | 0 | 20 | 1 |
| Database | 164 | 47 | 3 | 0 | 0 | 0 | 0 |
| Server | 241 | 39 | 0 | 4 | 2 | 3 | 4 |

The four Server additions against `1a63110b` are tracked in items
593 (source-pair rename), 601 (autoload shadow), 616 (foreign namespace
references) and 595 (pack synchronisation). Item 640's open-buffer scan
case passed on this repeat.
[Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15886926522)
[Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15885641079)
[Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15890047404)

The focused protocol run reproduced items 619–621 and two navigation
observations against the release binaries. With the effective settings,
pack scan and opened document settled, both `1a63110b` (using the item
570 import rewrites) and `01330b1e` returned null for recursive linked
editing and only the top-level incoming classmethod call, with no
outgoing call. The pinned Tclsh 8.4–9.1 and Jim return 21 for the
recursive function's input 8. Tclsh 9.0 and 9.1 return `{1 1}` for
the direct and sibling classmethod invocations. Tclsh 8.6 lacks
`classmethod`. Tclsh 8.4, Tclsh 8.5 and Jim lack TclOO.
[Focused protocol archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47415193589/artifacts/15890351430)

## Closing scope agreed on 4 December 2026

The owner agreed to track the remaining extraction in item 644. The
shipped seven crates, shared Session and native, browser and WASI wiring
are covered by item 290. At `577941d53` the transport has 49,614 Rust
lines in its 162 paths without `test` in their names. It still has 115
paths with inherent `Backend` methods and uses `tcl-lsp-db` directly.
The measured normal dependency counts, excluding the transport
package itself, are 464 native, 239 browser and 232 WASI. The native
count includes the installed catalogue.
[Remaining extraction](../../../../design/workspace/290-lsp-server.md#remaining-transport-extraction-item-644)

## Close-out local verification on 4 December 2026

At `de3d6b298` workspace Clippy passed with all targets and warnings
denied. All 15 targeted public contracts passed. The generated
`deny.toml` block reproduced byte for byte. The full gate run passed
48 of 50 checks, matching the independently run concurrent base
`b0cf4d041`. The two failures were `owner-resolution` and
`file-sizes --check`, tracked as compiler items 639 and 643.

The hosted native revision `d30cf71ad` has identical production code
and integration test sources. The only subsequent Rust change makes
one server unit test's existing empty exclusion-list expectation print
the actual list on failure.
[Native workflow](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425682848)

The complete `c18b90a69` hosted matrix produced Core 4,230 passed
and 1,017 failed, Database 164 passed and 47 failed with three existing
opt-ins, and Server 239 passed and 41 failed. Core and Database had
the same failing names as `1a63110b`. Compared with `2e1941cd`, Core
had 20 additional and one cleared name, and Database was unchanged.
Server added six names and cleared two against `1a63110b`, or added
four and cleared three against `2e1941cd`. Items 593, 601, 616, 556/561,
604 and 605 cover the six additional Server names. The namespace rename
returned null on the collision request and the Tk pack case reported
unavailable overlay context, matching items 604 and 605.
[Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47420579794/artifacts/15891781722)
[Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47420579794/artifacts/15890650808)
[Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47420579794/artifacts/15892852874)

The hosted browser release at `c18b90a69` built. The direct host test
passed the supplied hook and warm source edit, autoload from the
configured `tclIndex`, and all eight shipped packs. Item 587 interrupted
the naming proof. The VS Code web run reproduced both navigation
timeouts in item 588 and both diagnostic checks in item 592.
[Browser archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47420579717/artifacts/15892183713)

The final production tree also built a browser release at `4c22c52ca`.
The direct harness again passed the supplied hook, warm source edit,
configured `tclIndex` and eight shipped packs before the known
opaque-source assertion in item 587. The web smoke reproduced both
navigation timeouts in item 588 and passed both diagnostic checks in
item 592 on this run.
[Final browser archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425595256/artifacts/15894930189)

The `c18b90a69` WASI release built and all 27 unit tests passed. All
12 EOF lifecycle runs returned the expected exit status 1, with
identical module and source-manifest checksums before and after. The
direct WASI host passed the supplied hook and warm edit before reaching
item 587.
[WASI archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47420579717/artifacts/15893865902)

The final hosted Database inventory at `d30cf71ad` has 163 passed,
48 failed and three existing opt-ins. Item 645 records its one addition
against both bases, `it_2::overlay_generations::an_abstention_runs_again_once_the_overlay_is_installed`.
The failure occurs in the last no-op synchronisation assertion, after
the installed generation produced the unit and its rewrites. The same
Database package sources and dependency tree passed that case at
`c18b90a69`.
[Final Database archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425682848/artifacts/15893906545)

The final hosted Core inventory at `d30cf71ad` has 4,230 passed,
1,017 failed and zero ignored. Its failing names agree with
`1a63110b`. It adds the same 20 names and clears one against
`2e1941cd`. The ordinary `core_units` process again hit item 598.
The comparison uses the archived 16 MiB retry of that complete
test target.
[Final Core archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425682848/artifacts/15896007400)

The final production tree at `4c22c52ca` also built the WASI release.
All 27 unit tests passed, and all 12 EOF lifecycle runs returned the
expected exit status 1 with unchanged module and source-manifest
checksums. The supplied hook and its warm edit passed. The direct
harness stopped at the tracked opaque-source naming assertion in
item 587.
[Final WASI archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425595256/artifacts/15896296897)

## Final comparison on 4 December 2026

The core and database archives above ran at `d30cf71ad`. The complete
local Server suite ran at `de3d6b298`, which has the same production
code and the same three integration suites. The local run covered the
library, every integration target and the doctests in batches sized
for the available disk.

| Suite | Passed | Failed | Ignored | Added vs. `1a63110b` | Cleared vs. `1a63110b` | Added vs. `2e1941cd` | Cleared vs. `2e1941cd` |
|---|---:|---:|---:|---:|---:|---:|---:|
| Core | 4,230 | 1,017 | 0 | 0 | 0 | 20 | 1 |
| Database | 163 | 48 | 3 | 1 | 0 | 1 | 0 |
| Server | 242 | 38 | 0 | 3 | 2 | 2 | 4 |

Items 601, 646 and 597 cover the three additional Server names against
the immediate base. Items 601 and 597 cover both additional names
against the original base. Item 645 records the additional Database
name against each base. The Core difference against the original base
has the same names as the earlier comparisons.

The focused protocol run at `d30cf71ad` passed the new lone-CR
formatting test. The formatting family ran as nine passed and one
failed on the final tree and with the pre-290 release executable
through the same public test client. In both local runs the 500-level
test timed out waiting for workspace readiness. On the hosted final
run it reached the formatting request and received null. The focused
protocol inventory also reproduced items 619–621 and the previously
observed navigation and range semantic-token failures.
[Focused protocol archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425682848/artifacts/15895654630)

The close-out pull incorporated the concurrent compiler revision
`a5aa58066`. Compared with the verified LSP checkpoint, the locked
native tree adds exactly `tcl-native-plan` and `tcl-compile` and now
has 466 dependencies. Both standalone host manifests requested a
lock update under `cargo tree --locked`. The close-out regenerated
those lockfiles with Cargo and measured 241 browser and 234 WASI
dependencies. During close-out, item 292 synchronised the Pages
workflow's canonical source with the installed workflow for its
new crate trigger. Item 647 tracks the native limit.

The final hosted Server suite at `d30cf71ad` also completed, with 240
passed, 40 failed and zero ignored. It added four names and cleared
one against `1a63110b`. Items 593, 601, 556/561 and 605 cover the four.
It added two and cleared two against `2e1941cd`, with items 601 and
605 covering its additions.
[Final hosted Server archive](https://github.com/bitwisecook/tcl-lsp/actions/runs/47425682848/artifacts/15897896840)

The close-out registered `tcl-native-plan` in the compiler rank and
crate-role ledgers and regenerated `deny.toml` with
`cargo xtask crate-layer --write`. The generator accepted 362 crates,
323 bans and 47 exceptions. The targeted owner-resolution replay
confirmed that the moved Documents capture route and the two native
descriptor crate identities now resolve. Item 648 tracks the remaining
extension-trait route alongside the existing compiler naming issue 639.

The full merged replay at `07f414778` passed 46 of 50 gates. The
`owner-resolution` and `file-sizes --check` failures are recorded in
items 639, 643 and 648. The `walker-ownership` and `module-layers`
messages also reproduce byte for byte on the compiler parent
`96f658fd4` and are recorded in item 649. `crate-layer` passed after
the regenerated policy reproduced byte for byte.
