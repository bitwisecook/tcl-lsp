# Current LSP naming migration state

## Data and source extractions: 118a, 251/281

All three items are implemented on `work`. 118b's model generator,
vocabulary-comparison cleanup and data encoding remain separate work.

- `tcl-bigip-schema` owns all 575 BIG-IP schema data files. Their bytes are
  unchanged apart from one profile-default documentation link. The registry
  neither contains nor depends on the schema. Generic consumers use
  `tcl-bigip::schema`; the schema's workspace dependency is `tcl-dialect`.
- `tcl-source` owns configured CST, segmentation, pack syntax, word geometry,
  source provenance, spelling helpers and structural recursion limits. Its
  four foundation workspace dependencies and `strsim` form an 18-package
  normal/build cone. Recovery diagnostics and binding stay in the compiler.
  The unused registry-dispatched CST descent API and compiler re-exports are
  removed. The dependency policy rejects upward source/schema edges.
- SslicTcl uses the source crate and its normal/build cone falls from 126 to
  101 packages, with no compiler or registry. Registry-pack parity tests live
  in SpecTcl. SpecTcl's source readers use `tcl-source`; optimiser/evaluator
  hooks and binding claims retain the compiler dependency.

Validation:

- All 30 schema tests pass, including the two goldens that passed before the
  move: `/tmp/118a-schema-tests-work.log`,
  `/tmp/118a-registry-baseline-work.log`. Schema Clippy and the two
  dependency-policy tests pass: `/tmp/118a-schema-clippy-work.log`,
  `/tmp/118a-layering-tests-work.log`.
- All 150 source tests pass; two existing manual campaigns remain ignored:
  `/tmp/source-tests-final-work.log`. The frozen segment oracle's three
  stale trivia expectations were reproduced before and after moving it,
  then corrected to compare semantic fragments, with a separate lexer
  oracle for retained separators. It covers 256 installed Tcl corpus files;
  the lexer differential covers 21,408 nested bodies in 175 files under
  three dialects. Baseline: `/tmp/source-differential-baseline-work.log`.
- All 84 SslicTcl tests, eight relocated registry-pack parity tests, three
  shipped-pack goldens/upgrades and four public compiler boundary tests pass:
  `/tmp/source-sslictcl-tests-work.log`,
  `/tmp/source-spectcl-parity-tests-work.log`,
  `/tmp/source-spectcl-source-tests-work.log`,
  `/tmp/source-compiler-boundary-tests-work.log`.
- Workspace all-target checking and Clippy, offline x509 Clippy and all four
  x509 tests, and runtime Clippy pass:
  `/tmp/source-workspace-check-work.log`,
  `/tmp/source-rust-check-final-work.log`. The two existing VM name-prefix
  joins now use the naming owner; VM library Clippy passes:
  `/tmp/source-vm-owner-clippy-work.log`.
- All 12 host lockfiles resolve offline, with external package versions
  unchanged: `/tmp/source-host-lockfiles-work.log`. Current shard metadata
  covers 227 targets. Python, Rust-test, LSP and SpecTcl CI path classifiers,
  moved smoke ownership and heavy-tier identities follow the new owners.
- The 50-gate architecture batch initially passed 44 checks; all six failures
  and the module ledger now pass in the focused recheck:
  `/tmp/source-rust-drift-final-work.log`,
  `/tmp/source-architecture-final-work.log`. This includes owner resolution,
  layering, pack goldens, registry axes, source/segmentation ownership and
  generated inventories. The upstream truncated VM test licence notice is
  repaired. The Rust-tail checks pass: all 353 core command backings agree, embedded
  SslicTcl source data is valid, all 35 C-API exports have ownership rows,
  authored native/WASM header declarations agree with their exports, and
  every xtask gate is reachable: `/tmp/source-rust-tail-work.log`. The
  optional wasm32 header compilation was skipped because wasi-sdk was not
  configured in that check; no compile result is claimed.

Remaining validation obligations before a PR:

- `prep-pr` formatting, generation and editor checks completed; the full
  workspace Rust smoke compilation was stopped at 97% disk usage before
  exhaustion. No ENOSPC occurred. Full smoke remains unexecuted:
  `/tmp/source-prep-pr-work.log`.
- Word-expression differential: the same three failures before/after
  extraction (`jim_expression_substitution_is_never_a_literal`,
  `owner_matches_oracle_on_edge_cases`, `owner_matches_oracle_over_samples`).
  Pack source execution: the same two failures before/after
  (`a_reference_body_answers_through_the_host_as_the_procedure_does`,
  `a_derived_body_runs_under_the_release_the_call_is_analysed_under`). Both
  comparisons have zero new failures against the actual `ea2497682`
  checkout, then restore `work`: `/tmp/source-word-baseline-work.log`,
  `/tmp/source-word-boundary-tests-work.log`,
  `/tmp/source-pack-baseline-work.log`,
  `/tmp/source-spectcl-source-tests-work.log`.
- The manual test-cleanup survey reports candidate growth across existing
  and relocated modules. No allowances were raised; item 499 retains review
  and inventory reconciliation: `/tmp/source-test-cleanup-work.log`.

The [build-cost record](../build-test-cost/current-state.md) contains the
measured dependency cones and edit probes: a segment edit rebuilds exactly
source and SslicTcl for the selected SslicTcl library; a registry edit rebuilds
zero packages there. Clean cold/release timings remain explicitly unavailable.

Development pushes use the explicit `work` exception. No PR merge is
requested or authorised by that exception.

## Name-key extraction: 248

Implemented on `work` under the owner's minimal-check direction for the
registry and compiler split: `cargo fmt --check` and `cargo check --workspace
--all-targets --keep-going` (green except `tcl-runtime`'s existing
`have_tommath`-gated `crate::expr` reference, untouched here), `cargo test -p
tcl-names`, and the `module-layers`, `retired-api-gate`, `owner-resolution`,
`crate-layer`, `memo-type`, `walker-ownership`, `grammar-bypass` and
`release-table` gates. Deferred to the end-of-stage pass: workspace clippy,
`make xtask-gates`, and the failset comparisons for `tcl-compiler`,
`tcl-compiler-it`, `tcl-codegen`, `tcl-lsp-core`, `tcl-lsp-server`,
`tcl-explorer` and `tcl-spectcl`; no baseline was taken. `test-cleanup
--check` is red on `work` already (its inventory grew across many crates);
its rows for the moved test modules are regenerated in that pass. The
departures from the design are in its
[as-built section](../../design/compiler/crate-split/03-tcl-names.md#as-built-item-248-27-november-2026),
and the rebuild record in
[build-test-cost](../build-test-cost/current-state.md#item-248-step-3a-tcl-names-before--after).

## Benchmark, test boundaries and runtime repairs

- BPF signed division's public regression passes on the combined in-tree
  eBPF VM and native CPU-v4 SDIV/SMOD implementation. All 13 signed-arithmetic,
  9 socket-filter and 32 codegen tests pass. They cover mixed signs, zero
  divisors, MIN, wrapping overflow, the CLI and the offset-qualified v4 forms.
  The earlier rbpf magnitude workaround is superseded by the shared engine
  changes. Logs: `/tmp/bpf-combined-signed-tests-work.log`,
  `/tmp/bpf-combined-codegen-tests-work.log`. All-target BPF Clippy passes
  with warnings denied (`/tmp/bpf-combined-clippy-work.log`).
- Item 499's survey is implemented. Its current reconciliation obligation
  is recorded above. The earlier baseline passed `--write` and `--check`: 2,704 modules, 13,346 candidate function bodies, 48 crates.
  All 4 recogniser/ratchet tests pass. This is a documented syntactic review
  queue, not a claim that every listed assertion is invalid or that all
  implementation assertions have been found. Logs:
  `/tmp/item-267-survey-recogniser-final-work.log`,
  `/tmp/item-267-survey-shrink-final-work.log`,
  `/tmp/item-267-survey-check-final-work.log`. Ordinary integration tests are now
  excluded from library-private name matching: Rust privacy makes their public
  external receiver fields false positives. No increased ledger allowance was
  accepted.
- Item 106a's scripts/CI harness is implemented, with the current measured
  baseline in the [single build-cost record](../build-test-cost/current-state.md#now-1-analysis-and-engine-baseline-106a).
  Small, large, source and VM cases have independently preserved artifacts in
  [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/45997018051).
  Large cold/restart scans time out after 600 seconds; source navigation gives
  no valid samples. Their rows are explicitly unavailable, while source
  formatting now accepts 20/20 samples. Tcllib's three runners shut down
  before upload (exit 143); its row is infrastructure-unavailable, with no
  elapsed-time claim or target inferred. A healthy-runner remeasurement is
  explicit follow-up evidence, not a fabricated baseline value. The owner chose scripts/CI scope with unavailable phase
  interfaces and unbuilt artefacts recorded explicitly. All 15 harness tests
  and Python lint checks pass. No release latency was measured in this agent
  worktree.
- Item 267's 43 public tests and one compiler-only guard unit test are
  implemented, with the 44 names retained. The hidden body facade is removed
  and the exported-body ledger is empty. The [assertion review](ownership/README.md#item-267-test-assertion-review)
  records what was removed. Compiler integration baseline: 182 passed / 127
  failed (`/tmp/item-267-public-tests-baseline-work.log`). Before the shared
  registry change, the public rewrite gave 184 passes / 124 failures with
  zero new failures and three corrected private-assumption failures
  (`/tmp/item-267-public-tests-final-work.log`). Those three are the two
  authored-namespace identities and the foreign-unit structural-key identity
  recorded in the assertion review. The remaining 124 failures are unchanged.
  The shared registry change moved Jim tests to `tests/jim` and replaced
  `ensure` with explicit surface installation; the extraction follows that
  layout. Compiler/compiler-it/xtask all-target Clippy passes with warnings
  denied (`/tmp/item-267-clippy-final-work.log`); combined integration
  validation gives 141 passed / 124 failed in general `it_4` and all 43 Jim
  tests pass (`/tmp/item-267-combined-harnesses-work.log`,
  `/tmp/item-267-jim-final-work.log`). Failure comparison confirms zero new
  failures (`/tmp/item-267-combined-failset-work.log`). The retained private guard passes
  (`/tmp/item-267-private-invariant-work.log`); all 44 names match
  (`/tmp/item-267-test-names-final-work.log`). `module-layers` passes with zero
  exported test-body modules (`/tmp/item-267-module-layers-final-work.log`). The shared branch now also includes `cbf9f4a5a`'s
  codegen variable-load fix. The current shard manifest proof passes for all
  219 targets (`/tmp/item-267-shards-final-work.log`), including the new
  Jim harness and the BPF signed-arithmetic binary.
- The five VM regressions were
  reproduced before editing (`/tmp/vm-five-gaps-baseline-work.log`). Repairs
  retain the default object superclass, report the missing method's original
  bytes, import a child trace into a fresh parent command-log frontier, log
  an eval-list's synchronous procedure-entry error, and implement Jim source
  metadata through the existing value owner. The complete `tcl-vm-it::it_5`
  repair comparison (`cd3ef9f1b`) is 792 passed / 16 failed before,
  798 passed / 10 failed after:
  zero new failures and all six strengthened tests fixed. The ten remaining
  failures are unchanged. Logs: `/tmp/vm-five-gaps-full-baseline-work.log`,
  `/tmp/vm-five-gaps-full-after-work.log`,
  `/tmp/vm-five-gaps-failset-compare-work.log`. The full-suite comparison uses
  the same strengthened tests and pinned interpreter paths on both sides.
  Focused Clippy (`tcl-vm`, `tcl-vm-it`, all targets, warnings denied) passes
  (`/tmp/vm-five-gaps-clippy-work.log`). The evidence check passes all 1,772 files
  (`/tmp/vm-gap-evidence-check-work.log`).
  Exact Tcl 8.4–9.1 and pinned Jim oracles are built. Their scripts and results
  are [TclOO/error frames](../../../evidence/tcl/tcloo-defaults-and-nested-error-frames.md),
  [Jim source metadata](../../../evidence/tcl/jim-source-metadata-round-trip.md)
  and [Jim copy/line width](../../../evidence/tcl/jim-source-metadata-copy-and-line-width.md).
  The limit regression checks the final frame; C Tcl 8.5's first command frame
  is `while {1} {incr x}`, while the VM's command-by-command polling reports
  `incr x`. That independent polling difference remains explicit.

The complete `make rust-check` passes on the combined tree
(`/tmp/goal-rust-check-final-work.log`): workspace and standalone-runtime
all-target Clippy, four offline-X.509 tests, all 50 drift gates, all 353 core
command backing declarations, source data and header/ownership checks.
Workspace formatting and whitespace checks pass. The full `make prep-pr`
remains incomplete: the Node 26.13.1 / npm 12.2.3, single-build-job attempt
reached its 1,200-second limit during the cold Rust generator build, before
smoke tests (`/tmp/goal-prep-pr-final-work.log`). No smoke pass is claimed.
The earlier attempts stopped at npm's unwritable default cache
(`/tmp/goal-prep-pr-work.log`, resolved with a workspace cache) and before
parallel-build disk exhaustion (`/tmp/goal-prep-pr-retry-work.log`); no ENOSPC
occurred. Older build units were pruned with the repository helper.

Node 26 frontend typechecks, report/studio lint, report asset drift and all
18 installer cases plus the release-installer smoke pass separately
(`/tmp/goal-node26-typechecks-work.log`); VS Code Prettier also passes
(`/tmp/goal-node26-checks-work.log`). The extension compile target's Rust
prompt-generation prerequisite was not bypassed; its complete gate remains
outstanding. Before a PR, complete `make prep-pr` on a warm or larger runner
and address the separately recorded deep-suite failures. These development
pushes use the explicit `work` exception.

The runtime's formal-usage adapter now reads the registry activation protocol's
variadic word. The focused public Tclsh-vector test passes for all five
releases (`/tmp/runtime-procedure-usage-oracle-work.log`). The broader runtime
parity test still fails with `ScalarNumericInputUnavailable`
(`/tmp/runtime-tclsh-parity-final-work.log`), independently of usage rendering.
The return-expression emitter uses its complete lexer-checked word without
Rust whitespace trimming. `return_expr_errors.tcl` gives byte-identical
public VM CLI stdout/stderr and exit 0 on all five releases
(`/tmp/return-expr-cli-compare-work.log`). This comparison guards the source
boundary; it does not claim that every pre-existing expression error frame
agrees with C Tcl.

## Item 498: bytecode tables

`tcl-bytecode-tables` now owns the literal and local tables, native literal
recipes and source error regions. `tcl-bytecode` re-exports them, preserving
assembly consumers' paths. The compiler and standalone runtime take the tables
directly; opcode edits have no production dependency path to either. The
compiler's assembly fixtures are dev-only; codegen owns its assembly test
lookup. Host lockfiles, ownership paths and CI closures follow the extraction.
The runtime classifier now excludes opcode-only changes.

Passed: all 53 existing bytecode/table tests (42 instruction/layout, 11 public
table contracts), codegen's end-to-end compilation smoke, and compiler/codegen
checks for every target, plus standalone runtime checks for every target
(with libtommath unavailable, as reported by its build script). Production
graph checks exclude `tcl-compiler` and
`runtime/rust` from the opcode dependency; the Python/report and query hosts
also lose that package. Every standalone host lockfile resolves with
`--locked`. Runtime, Python, root Rust, LSP E2E and SpecTcl CI
path contracts pass. The shard verifier fails on the same five pre-existing
unassigned targets with and without this extraction: `bpf-tcl::installs_surfaces`,
`tcl-cli::installs_surfaces`, `tcl-debugger::installs_surfaces`,
`tcl-registry::install_contract` and `tcl-vm-cli::installs_surfaces`.

Validation logs: `/tmp/item-498-bytecode-baseline-work.log`,
`/tmp/item-498-bytecode-tests-work.log`, `/tmp/item-498-codegen-smoke-work.log`,
`/tmp/item-498-compiler-check-work.log`, `/tmp/item-498-runtime-check-work.log`,
`/tmp/item-498-ci-paths-work.log`,
`/tmp/item-498-spectcl-paths-work.log`,
`/tmp/item-498-host-lockfiles-work.log`. Production graphs are
`/tmp/item-498-bytecode-tree-work.log` and `/tmp/item-498-runtime-tree-work.log`.

The current combined tree passes the complete `make rust-check`; its log and
remaining pre-PR obligations are recorded above. The initial extraction's
`prep-pr` and `rust-check` timeouts are in `/tmp/prep-pr-item-498-work.log`
and `/tmp/rust-check-item-498-work.log`; they are superseded for Rust checks
by the complete current run. No implementation obligations remain for 498.

## Development push validation

The current combined tree's full Rust gate passes. The incomplete pre-PR
smoke/generation gate and independent passing frontend checks are recorded
above. Existing failure sets retain their exact validation logs; none is
presented as a complete CI pass. PR-stage gates remain required.

## Items 77 and 78 validation

The shared typed-key and answer modules are implemented in `tcl-core-types`.
Source command allocations retain original structured slots, and both engines
expose already-issued command handles through `CommandIdentityTokens`.
Command-slot and namespace queries use the shared answer vocabulary; rename
refusals use the common editor outcome and visible host responses.

Items 77 and 78 are complete. Validation passed: core types (60 tests),
runtime API identity (1), positioned source identity (3), VM identity (1),
standalone runtime identity (1), MCP refusals (2), and all 10 server
conditional-rename tests, including the missing-source refusal. The source
comparison reported `correct=2 abstentions=0 wrong=0`; each engine reported
`correct=3 abstentions=0 wrong=0`.

Before integration with the newer remote work, `make rust-check` passed,
including all 46 drift gates
(`/tmp/rust-check-complete-work.log`). Final lint after the E2E assertion
updates also passed (`/tmp/rust-check-lint-complete-work.log`). The existing
W210 probe now selects its already-filtered warning by its source span,
without parsing diagnostic display text. Packaged-server rejection assertions
require visible refusal reasons and pass focused Clippy
(`/tmp/tcl-e2e-refusal-clippy-work.log`); their execution remains in CI.

`make prep-pr` and the deep suites have not been run. The gate's optional C Tcl
header cross-check and WASI C compile checks were not run: no explicit Tcl
source was selected and wasi-sdk is unavailable. Enforced C-API/header ownership
checks passed. This is a development push under the `work` exception.
Before a PR, run `make prep-pr` and obtain the required deep CI results; no implementation obligations
remain for these two items.

The refusal fixture selects the unresolved `::util::scale` call in
`handover/oo-dispatch-probe/editor-actions/workspace/nosource.tcl` at zero-based
line 1, character 26. Its standalone local `doubled` rename returns edits,
consistent with Workspace C in `editor-actions/results.txt`; the historical
Workspace B refusal used an indexed companion file. These regressions exercise
the unresolved call's refusal without adding that workspace configuration.
No fixture source was changed.

Reproduction: the naming contract's
[typed keys and naming answers](../../design/contracts/name-handling.md#typed-keys-and-naming-answers)
section links the source tests and both engine commands. Core/API checks are
`cargo test -p tcl-core-types --lib` and
`cargo test -p tcl-runtime-api semantic_identity --lib`; source identity runs
with `cargo test -p tcl-compiler --test semantic_identity_answer -- --nocapture`.
MCP runs with `cargo test -p tcl-mcp --bin tcl-mcp refusal_tests`; the server
runs with `cargo test -p tcl-lsp-server --lib conditional_rename_annotation_tests`.

## Registry facts verification

Snapshot: 25 November 2026. The shallow `work` checkout contains the
requested release-fact, descriptor, value-kernel, object-profile and channel
fact foundations. Engine implementations and later binding/body-unit/editor
migrations retain their existing owners.

Verified focused results:

- Release policies: 211 dialect tests and seven extractor tests; the actual
  `release-facts --check --verify-sources` command also passed against all
  five pinned C Tcl references and the historical Jim operator sources.
- Evaluation contexts and completion boundaries: 14 tests; body execution
  and Thread: 14 tests. Native execution evidence covers the interpreter
  limit callback, TclOO activations, Thread coordinates and procedure
  completion order under the releases recorded in each note.
- Existing object-system profiles: 51 registry tests, three Studio tests and
  five core tests and the focused server test passed.
- Value kernel: 14 literal adapters, one registry bridge, four lower-kernel
  tests and 20 interval tests passed. The SCCP filter passed 17 of 18; its
  remaining materialised-condition failure is recorded in the existing
  [test-scrub ledger](../test-scrub/ledger/dataflow-optimiser.tsv).
- Channel options and protocols passed all 23 tests, including direction-mask,
  empty-mode and strict-boolean corrections and all five native interpreter
  witnesses. Both source-operation continuation tests passed with negative
  controls for absent and synchronous execution contracts.

The initial registry run and a separate clean `work` checkout each passed
2,057 tests and failed the same 12 tests. The final registry run, with required
native Tcl witnesses, passed 2,099 tests and failed eight; all eight also fail
on the clean branch. The final rebuilt registry binary reproduced that result
after the catalogue-alias and upstream-conformance integration. No new registry
failures remain.

`make rust-check` passed, including all 49 drift gates, and `make prep-pr`
passed with 31 smoke tests across 16 targets. The final Tcl source checks,
callback inventory, pack snapshots and command-backing reports agree; the
backing report has zero disagreements for 353 core commands.

The upstream conformance harness keeps its dedicated oracle workflow. The
shard manifest now verifies its workflow, bootstrap script and test command;
its selected job and step must run unconditionally and report failures. The
plan-row gate verifies the existing conformance rows for all 25 active or
implemented migration items.
Local check output is under `/tmp/*-work.log`, not committed as evidence.
Reproducible Tcl observations are indexed from
[the evidence collection](../../../evidence/tcl/README.md).

The remaining registry baseline failures are `format_folds_fixed_float`,
`string_value_folds_match_tcl`,
`normal_case_source_layout_keeps_native_compiler_decline_and_error_residuals`,
`source_aware_pattern_layouts_accept_proven_options_and_terminators`,
`resolve_invocation_exposes_subcommand_effects_through_one_semantic_view`,
`original_logical_case_role_projection_keeps_selected_options_and_body_residuals`,
`source_case_clause_projection_keeps_counted_bytes_and_unknown_option_selection`
and `authored_source_patterns_keep_payload_unknown_and_refuse_uncertain_layout`.

The evaluation-context ratchet records 560 undeclared rows, including 13
core rows; it prevents new gaps rather than asserting catalogue completeness.
Remaining source-generation obligations include full usage/arity extraction,
specialised release-enum migrations and Jim math build guards. Protocol-aware
completion, hover and W214 consumers, channel-instance checks, package
activation, binding transitions and engine migrations are not supplied by
these metadata foundations. No numbered item is marked complete until its
own completion tests pass.

## Item 93 verification

The annotated-command probe passed all 48 frame cases under C Tcl 8.6.18,
9.0.4 and 9.1.0. It retained records at every marked site and matched Tcl in
all 33 comparisons where an existing LSP consumer did. Item 93 is complete.
[Probe results and reproduction](handover/oo-dispatch-probe/annotated-frame-commands.md)

Workspace formatting and Clippy, licence headers, Tcl evidence and the full
`make rust-check` passed before integration with the newer remote work. `make prep-pr` has not been
rerun during this task.

## Item 151 verification

The Unix lookup skipped a non-executable file earlier on PATH. The Windows
suffix fixture selected `.BAT` or `.EXE` according to the supplied
`PATHEXT` order, retaining the `9.1` in the basename. A direct package
lookup selected the executable `tclsh9.1` on a PATH that also contained
`tclsh9.0` and a non-executable `tclsh9.1` placeholder. The `tcl venv create`
regression confirmed that the generated wrapper launched `tclsh9.1` when
both versioned shells were present. The source-tree selection test passed
with all five pinned Tcl releases, as did the four
regex oracle tests, 33 lexer structural-index tests and four VM CLI
reference tests. The diagram test also passed using the shared PATH lookup
for its required `tclsh`. The source audit found no local Tcl 9 lookup
helper or direct VM CLI launch by shell name.

The 12 Tcl 9.1 registry tests also passed. Formatting, code generation,
frontend checks, installer checks and the initial 40 drift checks passed.
The final Rust gate's drift process and the Nextest smoke build were killed
by the host. The targeted smoke retry and final Clippy run were still in
progress at publication. The separate compiler integration build was also
killed before its tests ran.

## Item 153 verification

The three `item_153` release optimiser tests passed. The execution audit matched status, stdout and stderr on all 49 original/rewrite pairs. The targeted regex, error-variable, trace and representation fixtures agreed across the applicable Tcl 8.4.20–9.1.0 releases. The O116 witness also matched under an explicit ISO-8859-1 source encoding. [Execution audit](handover/oo-dispatch-probe/tcl-areas-head/README.md)

Workspace formatting, licence headers, Tcl evidence and host lockfile checks passed.
The full Rust and pre-push gates received SIGKILL while compiling the compiler
crate. The pre-push run completed TypeScript and Python formatting before
stopping at editor catalog generation.

## Item 26 verification

The six membership cases ran under C Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0 and Jim 0.84-15-g2f8e155. All five `membership_precedence` tests passed in the VM's `it_2` target, the standalone runtime library and the compiler's `native_arithmetic_conformance` target. The compiler tests covered advisory folding and both analysis entry points. The `tcl-expr` and `tcl-dialect` library suites passed all 393 tests. [Reference interpreter evidence](../../../evidence/tcl/expression-membership-precedence.md)

After rebasing onto `049a4fe74e`, `make rust-check` passed, including all 40 drift checks. `make prep-pr` completed on identical code before the catalogue-only rebase. The final-base reruns reached the smoke build and received SIGKILL while compiling the `tcl-compiler` test binary. CI carries the deep suites.

## Paused on 19 November 2026

The owner paused the naming, test-scrub and shared-parser work. The hourly check is disabled. Start with the [coordinator handover and thirteen area handovers](handover/pause-2026-11-19/coordinator.md) for the saved work, last measurements and restart order. The seven owner decisions below stand. Final workspace formatting passed. The pause run passed 38 of 40 drift gates and strict all-target clippy stopped on a compiler lint. See the [exact failures and owners](handover/pause-2026-11-19/coordinator.md#final-pause-checks).

Earlier measurements include a 15 November 2026 snapshot. Results apply to their captured source and stated purpose. **The LSP is not release-ready.** Sections below the measured state are dated snapshots from 4 to 13 November.

## Burn-down restarted with new sessions, 17 November 2026

Every hand-written Rust file under `rust/` and `runtime/rust/` is at most 2,000 lines (`docs/work/file-split/README.md`); the split moved items without renaming them, and test paths gained a module, so failing lists are compared by last path segment. The sessions that worked until 16 November were paused for the split and then replaced on the owner's instruction. Each left a hand-over in `docs/work/name-handling/handover/<slug>.md`, its last failing list in `docs/work/name-handling/lists/<slug>-failing-2026-11-16.txt`, and any unfinished work as `docs/work/name-handling/patches/handover-<slug>-*.patch`. The new sessions, their models and how they work together are in `docs/work/name-handling/handover/successors.md`. The area sections below are the outgoing sessions' notes and name pre-split paths; a successor replaces its own section with a current snapshot after its first full run.

## Test scrub ordered, 17 November 2026, 20:15 UTC

The owner asked for a deep evaluation of the tests: what overlaps, and which failing tests are worth making pass. Method, inventory, verdicts and the families each session triages are in [`docs/work/test-scrub/README.md`](../test-scrub/README.md). Every session finishes what it has in hand and then writes its ledger before any further fix; nothing is deleted until the coordinator has sampled the ledger. At 22:40 UTC twelve of thirteen ledgers are signed off (3,252 failing tests: 62% hold behaviour worth making pass, 25% fail because the test is wrong, 9% are re-pointed, 4% go; about sixty wrong answers found, fixed before missing facts). First reading: 37,567 tests, 3,743 failing by the morning's lists; of the failing, 564 cite tclsh or Jim, 497 cite an issue or contract, 2,333 run Tcl source and cite nothing, 349 hold an internal structure.

## Owner decisions and restart, 19 November 2026

The owner authorised replacement workers for the thirteen areas in [the roster](handover/successors.md). Each replacement inherits its named area's handoff. The original Claude sessions remain paused. The coordinator enabled the replacement hourly check at minute 52 on restart and paused it at the owner's next stop request. The scoreboard below is the last measurement from the pause. Each area reports its first new count against a clean `origin/work` baseline.

Use the most precise answer the selected dialect supports and the available facts prove. Use C Tcl 8.4–9.1 and the latest Jim Tcl as the oracles for their respective dialects. Put iRule and iApp questions that need a device in [the BIG-IP checks](bigip-name-checks.md).

1. **Tooling test edits approved.** irules-registry-tooling owns all the edits enumerated in the [scrub approval table](../test-scrub/README.md#owner-approved-edits). Approval allows implementation. Keep each survivor's coverage and measure the result.
2. **Live reference inlining approved.** live-inlining may replace `the_live_compile_splices_no_reference_body` with the documented differential guard and switch on `LIVE_REFERENCE_INLINING` in its own commit. Follow the handoff for the ClausePlan review, pack-loading fuzz run and fresh off/on measurement.
3. **iRule simulator.** execution uses **C Tcl 9.1** as the physical host. Values use the host's representation. F5 source escape grammar and logical name and expression behaviour come from the installed simulation hooks. Prototype the split and record any TMM-dependent observations in the device ledger.
4. **Package presence.** tk-oo publishes a widget or object instance only when the factory's package is proved available at that call. A user-configured entry point can establish the execution path through a successful package load. Trace the load to the call. A conditional or caught require alone leaves availability open. Repair the fixtures with the product change.
5. **Alias diagnostics confirmed.** Report a proved error from an alias-captured word once at the word in the alias definition, when a proved call reaches it, with no fix. Landed in `00e24edd`.
6. **Switch-to-dict refactors.** lsp-features reviews each of the nine fixtures against the selected dialect and amends the contract. Offer the edit wherever the surrounding program proves it equivalent. Exhaustive coverage of the possible subjects can rule out a missing-key error. A dead assignment can allow a different final value when the store has no observable effects and the rewrite also preserves completion, errors and the command result wherever observed. For example, a reachable missing-key error still changes control flow even if the variable is never read. Give a disabled action with the outstanding reason where proof is missing. Keep oracle witnesses for both outcomes.
7. **Profile changes confirmed.** A dialect-only flip keeps the engine's expression language. A native whole-release flip moves engine and dialect together. Refuse use of surviving state the destination engine cannot represent and rederive pure caches.

### Instructions for the thirteen successor sessions

Read your own [18 November handoff](handover/pause-2026-11-18/) and the [scrub ledger](../test-scrub/README.md). Start from fresh `origin/work`, rebuild Jim with `bash scripts/dev/ensure-jim-oracle.sh`, export the printed `TCL_LSP_JIMSH`, and set `TCL_LSP_REQUIRE_ALL_TCL_ORACLES=1 TCL_LSP_REQUIRE_JIM_ORACLE=1 TCL_LSP_REQUIRE_TCLSH=1`. Take the clean-head baseline before applying your in-flight patches from the handoff. Keep rejected patches and probes in the roles their handoffs specify. Before every push on `work`, run `cargo fmt`, `cargo clippy --all-targets` and `make xtask-gates` on the final rebased tree. Read new rulings here or in the scrub README and acknowledge any request that was waiting on delivery.

1. Take the [open wrong answers in the coordinator handoff](handover/pause-2026-11-18/coordinator.md#open-wrong-answers-in-the-order-i-would-resume-them) first. **dataflow-optimiser has two requests to acknowledge.** Fix O129 rewriting `set x [split ""]` to `set x {{}}` (#2418). The witness is `procedure_summaries::split_of_the_empty_string_is_the_empty_list`; the expected list length is zero. Also review and approve or decline taint's advisory solver mode A. Start with `incr`, use a distinct advisory result type, compare strict `sccp.values` byte for byte over the corpus, keep plain Tcl on one solve and include the f5-irules negative control. values reviews the prototype.
2. lsp-features measures `tcl-lsp-core` integration targets `it_2` through `it_5`. irules-registry-tooling completes the unmeasured-crate sweep and reruns the analyser-binding, class-facts and tk-oo ledgers. server-e2e-db times the long or unfinished DB integration tests individually, including `it_5` and `interned_gc`, then hands the slow cases to analysis-performance.
3. analyser-binding has first offer of the declared-frame collector work at `issues/dataflow-2` commit `429ef5da`. Verify on a rebased copy before landing on `work`. Six regressions were measured fixed and the remaining merge was unmeasured. The four issue sessions are separately paused.
4. For #2543, the per-database table and single-entry eviction landed in `2a026629`. Recheck that head with the server handoff's driver, then attribute the residual 2.7 MB per round. Keep the issue open pending evidence.

### Replacement workers and outstanding baselines

Six workers cover the thirteen area handoffs in this coordinator chat. Progress and counts are tracked by area. Use the worker in the first column for messages about any area on that row.

| Worker | Areas | First work |
| --- | --- | --- |
| dataflow_optimiser | dataflow-optimiser, values, taint | O129 witness and advisory solver prototype. Seek an independent reviewer for the prototype. |
| diagnostics | diagnostics, tk-oo | Strict rename, I230 and Jim W210 witnesses. Coordinate the stale global with analyser-binding. |
| analyser_binding | analyser-binding, class-facts | O101 and O103 binding, rename trust, renamed class and stale global. Inspect the collector WIP separately from its probes. |
| execution | execution, live-inlining | Four bytecode mismatches, shared oracle bootstrap and ClausePlan review with analyser-binding. |
| lsp_features | lsp-features, server-e2e-db, analysis-performance | Core integration measurements, DB timings and the compiler's parallel-only failures. Carry per-test evidence into the performance queue. |
| irules_registry_tooling | irules-registry-tooling | Oracle pin verification, crate sweep, ledger truth pass and approved test edits. |

**Dataflow decision, 19 November.** The solver owner acknowledged both lost requests and approved mode A for an `incr` prototype. Resolve advisory facts through a type-level mode with a distinct result, confined to F5 handlers and rule procedures, consumed only by `semantic_values`. Use separate memo entries for advisory results and keep strict reachability independent. Check strict `sccp.values` byte for byte in stable SSA-key order across corpus and sample functions. Include the F5 negative in `release_optimiser_safety`. Production landing awaits the differential and independent review.

**Oracle baseline.** execution found that the Jim bootstrap pin predates upstream HEAD and the required-oracle harness checks its patchlevel. execution verifies the interpreters and irules-registry-tooling owns the pin correction. Every new measurement records the source head and actual Jim version. Historical counts below retain their original date.

**Unmarked switch subject, 19 November.** class-facts may correct the two marker-only expectations named in its handoff for a selected C Tcl 8.5–9.1 release. With `set x -glob`, `switch -exact $x {-glob {set y MATCH} default {set y NO}}` returns `MATCH` on 8.5.19, 8.6.18, 9.0.4 and 9.1.0. C Tcl 8.4.20 raises `bad option`; Jim 0.84-15-g2f8e155 raises `wrong # args`. Preserve the option-value versus marker control, distinguish the actual selected release in the Logical fixture, and leave the subject layout unknown when the context cannot prove it. Record the F5 case for device verification.

**Restart evidence.** All thirteen queues have been acknowledged. The five C Tcl releases above and latest Jim all returned zero for `llength [split ""]`. This establishes the oracle side of O129. The product fix and clean-head suite counts are pending. For the database, the server handoff records a completed 507-second `it_5` run on `a375d8656`; per-test timings are outstanding. The two compiler tests also fail in the full `command_binding::` group on one thread. Investigate order-dependent state.

**Hourly check, 19 November at 11:52 UTC.** Tooling published the latest Jim pin in `a6c66517c7` after the all-oracle validator, fmt, clippy and 39 drift gates passed. On clean `079afe5230` with all oracle flags and latest Jim available, lsp-features measured `tcl-lsp-core` integration failures of 26/294 (`it_2`), 25/289 (`it_3`) and 47/322 (`it_4`), zero skipped. Those targets use C Tcl witnesses. The four-target run on the corrected pin, including the Jim-checking `it_5`, is tracked separately. diagnostics owns the shared compiler baseline, analyser-binding the registry baseline. The declared-frame merge and #2543 residue still lack new measurements. All six replacement workers acknowledged the parser audit.

**Coordinator decision.** Use the selected command's existing evaluator and value grammar for a literal fold, including its error and string result. Retain the original command when equivalence cannot be proved. dataflow-optimiser owns the confirmed wrong rewrites in the scrub table. For O103, compare the bare unresolved name control to an actual rebinding handler. All six oracles return 99 for `proc answer {} {return 42}; proc f {} {set y [answer]}; proc unknown {name args} {rename ::answer ::saved; proc ::answer {} {return 99}}; future; puts [f]`. Product verification is pending.

**Shared parsing review, 19 November.** All six workers contributed to the [audit of production readers](parser-audit.md). The [common-library plan](parser-crate-plan.md) maps the grammar families, inputs and proposed crate boundaries. Route strict literal evaluation through the selected command implementation first. Fix wrong product answers ahead of crate extraction. The owner subsequently authorised the crate splits and all consumer migrations.

**Integration hole closed.** On clean `a6c66517c7` with all six verified interpreters required, `tcl-lsp-core` integration failures were 26/294 (`it_2`), 25/289 (`it_3`), 47/322 (`it_4`) and 81/349 (`it_5`), **179 of 1,254 with zero skipped**. [Exact failures](lists/lsp-features-integration-failing-2026-11-19.txt). After the first build hit the memory limit, the complete compiler run on this head finished in 1,347.419 seconds: 11,289 passed, 1,871 failed and six skipped from 13,166 listed cases. Codegen `it_3` ran 279 cases with 254 passes, 25 failures and zero skips. DB per-test timings, the collector merge and the #2543 residue remain open. execution reproduced the 8.4 source error specifically through `source`; direct-file, literal catch, eval and uplevel controls matched.

analyser-binding reproduced O101 on the normal 8.6 optimiser path. The two-call witness changes from `no/yes` to `no/no` when the optimiser folds `info exists x`. The explicit rebinding and autoload O103 controls remained unchanged on the tested 8.6 path. Keep O101 active and verify O103 against the original entry conditions before claiming a product fault. In the renamed-class catch witness the actual `C create b` head at offset 54 has neither a class reference nor a constructor receipt. Offset 42 belongs to the rename operand. The LSP path still needs checking.

**Parser review assignments.** The verified wrong answers are in scope for the ongoing scrub. The crate extractions are assigned below. lsp-features owns a span-producing replacement-string reader with execution reviewing the shared `tcl-cmd-core::regex` change. diagnostics traced false I230 to advisory reachability after `db_eval` with a body role. Strict SCCP correctly keeps both arms; the bodyless `db_query` control can eliminate one. dataflow-optimiser accepted the solver fix. Tooling measured the `tcl-vm-wasm` native test target on `a6c66517c7`: two failed of four run. The failures are `byte_source_keeps_unicode_names_and_document_continuations` and `byte_source_preserves_distinct_opaque_and_replacement_names`. execution compared both with C Tcl 9.0.4. For the UTF-8 name and backslash-CRLF case, file and `source` return VALUE; the product's Document path behaves like counted `Tcl_EvalEx` and raises. For the opaque FF case the current fixture asks Document for a counted-byte result. Use the source-file oracle for Document, and exercise opaque counted bytes at the corresponding ABI entry. Preserve the decode error and require proof of the provider at that entry. These are native target results; browser execution remains to be measured.

### Shared parser implementation, 19 November

The owner authorised the complete [library and consumer migration](parser-crate-plan.md). The six active workers divide up the work by grammar and coordinate commits touching shared manifests. Each implementation passes its owner differential and its consuming product entry before the area marks it complete. The [audit](parser-audit.md) identifies the known wrong answers. Keep unsupported F5 claims in the device ledger.

| Worker | Library or shared entry | Consumer migrations and verification |
| --- | --- | --- |
| dataflow_optimiser | `tcl-numeric`, registry literal evaluation | Numeric/string/list/dict/sort/format folds on each applicable oracle, strict solver data retained. |
| execution | `tcl-value-syntax`, selected command semantics | VM, standalone runtime, bytecode and WASM entries. Check byte extents, list reading/writing, dictionary representation, Thread and source channels. |
| analyser_binding | `tcl-expr`, selected script/word and name owners | Compiler path and interpolation, value numbering, nested reads, TclOO and interpreter identities; compare incremental results with fresh runs. |
| diagnostics | Supplied level-word reader, shared format/scan/binary inspections | Frame selection with registry and execution; selected-expression diagnostics, taint, Tk and editor renderers. |
| lsp_features | Regex replacement/pattern spans and original cursor word | Hints, tokens, definition, code actions, BIG-IP symbols and editor consumers; keep source ranges and proof. |
| irules_registry_tooling | Pack, CLI, F5 host/embedded boundaries and drift checks | Spec Studio/SpecTcl, venv/sandbox, APL, tmsh, tools. Expose the configured existing lexer bracket-end reader for APL, preserving original bytes. Verify package or device questions at the corresponding entry. |

The owner requires every shipping parser and dialect-sensitive consumer to be accounted for. Use the [family register](parser-coverage.tsv) and the complete tracked-file inventory in the [crate plan](parser-crate-plan.md#coverage-and-sign-off). Mark a family complete only with a reviewed owner and caller inventory, public-entry evidence and a regression check. Unreviewed paths stay open.

**Parser integration checkpoint, 19 November.** The combined all-files inventory on `e1caf3e94d` contains 35,782 tracked paths and Cargo reports 304 targets. The first semantic pass identified [208 direct or default parsing call groups](parser-callers.tsv), each assigned for review. Resolving their enclosing method and repeated invocations gives 224 occurrences. The register also tracks independently discovered readers. Generated assets and non-Rust sources also remain in scope. The direct registry dispatch now returns an empty list for `split ""` on all six oracle cases. The original compiler O129 and I230 assertions both failed on clean `a6c66517c7`. Keep those wrong answers open until the public compiler witnesses pass on the combined implementation.

The clean `tcl-compiler` integration target `it_2` on `a6c66517c7` ran 501 cases in isolated processes with every oracle required. **359 passed, 142 failed, zero skipped**. This is the clean pre-migration measurement for that target.

**Hourly check, 19 November at 12:52 UTC.** All six replacement workers acknowledged their current areas. The clean compiler `it_2` result and [142 failing selectors](lists/compiler-it_2-failing-2026-11-19.txt) are recorded. Combined candidates address the O129 split rewrite, stale I230 after a body-role stub, and a computed command that could invalidate strict local rename. Their before-witnesses and post-fix registry/dispatch probes exist. Public compiler, LSP and server reruns are still due. O101 remains observable for a procedure with two callers. Collector `429ef5da` and the unmeasured fixture changes remain with analyser-binding. The strict-versus-advisory solver prototype and strict-result comparison remain open. The compiler library baseline has now completed independently on the same clean head: 8,863 passed, 1,457 failed and two skipped (10,322 total). The skipped cases are the analyser incremental/full fuzz comparison and the segmenter incremental/full fuzz comparison. Integration targets remain separate from this count. DB per-test timings, the GC case and a fresh #2543 growth trace are awaiting execution. The earlier 507-second DB total belongs to its historical head.

**Spec Studio option arity ruling, 19 November.** A selected dispatch branch or a comparison against the actual parameter can identify a candidate option. To declare that it requires a following argument, prove consumption and the missing-argument outcome at that invocation. Text in comments or data cannot grant that proof. Even `lindex $args 1` succeeds on an absent element. Preserve descriptive observations when a structured signature cannot be justified. Update the approved tooling test bodies to check both inert text and an actual enforced argument.

**Package identity ruling, 19 November.** A successful `package require` after arbitrary `package provide Tk 8.6` proves the version supplied to the package system. It grants no Tcl command implementation identity. Keep the selected stock factory only where configured entry or reached loader evidence proves that provider and the command binding survives to the call. Retain dynamic/replaced entries as unknown. The witness `package provide Tk 8.6; package require Tk; ttk::treeview .t` reaches the require and still raises an unknown command on every C Tcl oracle and latest Jim.

Apply the configured escape policy when a shared list reader receives selected word rules. The C 8.4/8.5 switch-arm list `\x41b` consumes all three hex digits and gives U+001B. C 8.6/9.0/9.1 and the pinned Jim return two characters beginning with U+0041. The value-syntax and tooling owners coordinate the shared correction and caller regression. Keep F5 behaviour requiring physical hardware in the [device ledger](bigip-name-checks.md).

**Second shared-parser development checkpoint, 19 November.** On `c989476b24`, workspace formatting and both generated inventories passed. The canonical gate run passed 39 of 40, including the three reviewed parser scopes, 657 owner-resolution rows and the registry/transfer inventories. Dialect drift found two GVN compatibility helpers constructing default grammars. Strict workspace all-target clippy reported five compiler lints, one late import, one needless borrow and three oversized functions. The selected-grammar correction is already in the next local batch. Keep the two DB timings, #2543, live-inlining comparison and collector A/B open.

The production optimiser on this checkpoint matched all 222 original/rewrite executions for the selected list, dictionary, sort and malformed-input cases. Spec Studio's importer passed in six modes for enforced option arity, inert text and the release-specific escape. The same checkpoint exposed a Jim O103 rewrite from 99 to 42 under an external rebind. That cause is being repaired. The expanded ownership gate inspected 6,241 Rust files and reported 9,273 structural or host-operation leads plus 168 explicit entry/default leads. The earlier 7,176-row register predates this expansion. Passing a signed scope applies only to that scope.

**Shared parser development checkpoint, 19 November.** The first combined batch moves numeric, value and expression parsing into shared crates, routes public consumers to them, and adds a parser ownership gate. Whole-workspace format checking passed. Canonical all-target clippy found two new registry lints (similar switch-binding names and a local import below statements). The combined gate run passed 37 of 40. It found a stale link to the extracted native string module, an expression owner manifest with an invalid gate and stale package identities, and a semantic-token module over the file-size limit. The link has been corrected. The remaining corrections have been prepared in the next integration. Individual crate checks are recorded separately. Publish this as a development checkpoint under the existing work-branch rule.

The hourly review confirmed O129's original programme now prints zero before and after the public optimiser on C Tcl 8.4–9.1 and Jim. Strict reachability on the eight I230 cases survived the SSA repair. The actual named tests and the broader caller inventory continue. The clean compiler measurement on `a6c66517c7` with every oracle required is 11,289 passed, 1,871 failed, and six skipped (13,166 listed). O101, the declared-frame collector, database timings, and #2543 remain open. Device-only checks remain in the [F5 ledger](bigip-name-checks.md).

**Declared-frame collector review, 19 November.** The unverified experiment at `429ef5da` copies newly appended point indexes. The recorder can also add evidence to an existing index. Absence of a point from one walk does not identify its evaluation frame. Carry the frame and origin of the recorded evidence through the merge, including updates to existing points. Check two-call O101, an ordinary declared body and a remote-frame body before remeasuring the earlier regressions. Keep the switch experimental pending that comparison.

**Editor grammar ownership, 19 November.** Zed compiles the APL tree-sitter grammar to C. Its outer grammar chooses the byte slice that reaches the injected Tcl grammar. Verify that boundary against the authoritative embedded-script reader on nested words, incomplete input and escaped delimiters. The downstream Tcl parser alone cannot recover bytes that the outer grammar omitted.

**Named incident rerun, 19 November at 13:44 UTC.** On clean combined `8d6ae9adde` with all six interpreters required, `tcl-compiler::it_2` passed the original #2418 / O129 regression. Two other selected tests failed. The original I230 assertion passed before the fixture failed to find `::p`. The O101 two-call witness still changes `no/yes` to `no/no`. These are three selected tests from a 501-case target. For the collector comparison on clean `a6c66517c7`, 65 compiler preservation controls pass and all six proposed fixes fail. The historical LSP indentation control needs a separate measurement.

**Hourly check, 19 November at 13:52 UTC.** All six replacement workers reported. The 24-case callback follow-up isolated 12 incorrect I230 reports for caller-visible or unspecified frame access. The own-frame and no-frame controls agreed in 12 cases. The strict optimiser retained both successors and made no edit. The named O129 regression passed, and O101 still changes the two-call result. New wrong answers include selected numeric/string options in the optimiser, member rename missing a captured compound name, and partial SpecTcl transition descriptors. These are in the [scrub](../test-scrub/README.md). Bytecode compilation matched 52 oracle instruction-offset and mnemonic comparisons on the final marker-remapping candidate across C Tcl 8.5, 8.6, 9.0 and 9.1. Clean DB timings, #2543 attribution and the collector A/B remain outstanding.

The worktree census matched all 35,804 tracked paths at `d9b4c677e6`. The [review register](parser-review) keeps 7,176 structural leads, many with open semantic checks. On the combined tree the standalone owner-resolution check resolved 657 contract rows. The official build exposed a shared glob type still pointing into the old crate, missing documentation for the SCF token API, and a clippy import-order violation. Corrections are in the next combined gate run.

**F5 CLI source comparison ruling, 19 November.** Treat separators and comments as insignificant only where the selected embedded Tcl grammar gives them that role. Preserve literal hash characters, whitespace inside values and incomplete or uncertain source. Test actual `f5 diff` output for a literal change, a comment and a separator-only change.

**Jim O103, 19 November.** The normal optimiser on `c989476b24` changes the output of the exact paused O103 programme from 99 to 42 on Jim when its external entry rebinds the called procedure. Five C Tcl releases preserve 99, and an external no-op gives 42 on all six. Analyser-binding and dataflow are tracing the selected binding proof. The [scrub row](../test-scrub/README.md#wrong-answers-found-by-the-scrub) includes the reproducer. A result proved under a hypothetical procedure binding is valid within that assumption. A source replacement requires proof that the actual selected entry reaches that binding, or an invariant over every allowed command binding at that site. Apply the same condition to procedure folding and constant substitution. Retain positive controls for an entry that proves the original binding.

**Hosted reference run, 19 November.** The dedicated [resolution-oracles run on `b528174d13`](https://github.com/bitwisecook/tcl-lsp/actions/runs/44541025331) completed the six syntax conformance targets. Current Jim arithmetic passed. The C arithmetic test stopped on the C 8.4 case `18446744073709551615 + 0`. The selected runtime returned −1 while the folder declined. That selector also failed on the clean baseline. The fail-fast driver left its later compiler, VM, codegen and runtime selections unmeasured. Keep those results open and run independent targets after earlier failures.

**Stale-global follow-up, 19 November.** At the guarded `eval $test` site, the retained value is `proc M {} {}` after both `global test; set test ...` and a fully qualified write. After a local-only write it remains `set x 1`. This holds in the checked C 8.6, 9.0, 9.1 and Jim analysis modes. The base analyser abstains at the downstream publication. Re-run the original guarded eval candidate and its negative controls before attributing a fault to frame restoration.

## Scoreboard, 18 November 2026, 11:55 UTC (at the pause)

Failing tests by area on the restructured tree, from the successor sessions' baselines and first pushes.

**Regression closed and its cause fixed, 18:25 UTC.** The source optimiser dropped a statement that runs: for `proc p {} {set n 1; foreach v [incr n] {}; puts $n}; p` the rewrite lost `puts $n` (tclsh 8.4.20 prints `2` then `0 {}`). `2743377c7` had let unreachable-code deletion (O107) fire again, and a second fault made it wrong: a loop over a substituted list is lowered as a possible-body region whose exit is reachable only through `cfg.analysis_edges`, which the SCCP solver never followed, so everything after such a loop was judged unexecutable. A guard had been hiding that by dropping every O107. Reverted in `c28e66c38`, then fixed in `a6898fb9e` (the solver follows an analysis edge from an executable block that completes normally; test `loops::the_code_after_a_substituted_loop_list_runs` on every tclsh) with O107 restored. `release_optimiser_safety` is 65 of 66 and runs before each of the dataflow area's pushes.

**Wrong rewrite closed, 20:19 UTC:** `release_optimiser_safety` is 68 of 68, `issue_2385` included. The test scrub has since found eight more wrong answers (list in `docs/work/test-scrub/README.md`); they are fixed before missing facts. `xtask` gates: 38 of 38 at 00:45 on `cef0f6cd`, run by the coordinator, after six breaks in a day (`owner-resolution` four times, `registry-axes` and `dialect-drift` once each), each from a push measured on tests alone; every session now runs the gates before a push that touches the compiler, the registry or an owner-named declaration. Earlier: `release_optimiser_safety::issue_2385`. For `set i 0; foreach ::x {1 2} {incr i $::x}; puts $i` O100 rewrites `puts $i` to `puts 0` (tclsh 8.4.20 prints 3): with a qualified binder the CFG builder keeps the `foreach` as one opaque call whose defs omit the body's writes. The `bytecode` issue session has it (fail closed first, then the expansion), announcing its `cfg_builder` changes to the dataflow area.

| Area | Failing | Of | Session |
| --- | --- | --- | --- |
| `tcl-compiler` (all areas below share this suite) | 1,891 of 13,154 at 08:55 on 18 November, the identical failing set with every oracle required, with Jim present but not required, and with no Jim at all (diagnostics; 321 of them are its ledger rows); 1,896 at 08:00 with every oracle required (with `tcl-registry`, which has none failing; `release_optimiser_safety` 68 of 68, 69 of 69 at 10:30 with the leading-`#` list case added); since then `940dcb50` fixed 72 against its base; earlier: the declared-frame collector and per-body lookup (`d5c22b33`..`fbf01c4c`, 07:36 on 18 November) fixed 265 against their base with none new, and `f6d942f3` fixed 48, so the areas are re-running their lists; 2,075 at 22:13; the count now moves as repaired tests go green or show their real cause (areas: values 296, taint about 180; includes the accepted exposures of the stock-object-type rule) | 13,153 | analyser-binding, class-facts, diagnostics, dataflow-optimiser, values, taint, tk-oo |
| `tcl-lsp-core` library (unit tests only; its integration targets `it_2` to `it_5`, about 1,254 tests, had never been measured when the pause came, and at least 24 fail) | 466 at 05:50 on 18 November with every oracle required (the same set without the flags; one scaling test excluded, see the scrub README), was 473 and 492 (semantic tokens 14; the 43 minifier naming-pass expectations are being retired by owner decision) | 3,653 | lsp-features |
| `tcl-lsp-server` end to end | 246 of 1,659 at 11:46 on 18 November with the oracles required (5 ignored); earlier 265 (navigation family alone, 09:20 on 18 November with the oracles required: 77 of 260, all ledgered) | 1,651 | lsp-features (navigation), server-e2e-db |
| `tcl-lsp-server` library unit tests | 92 of 1,006 at 11:46 on 18 November with the oracles required; earlier 109 | 1,002 | server-e2e-db (navigation reports to lsp-features) |
| `tcl-lsp-db` | library 55 of 206 at 11:46 on 18 November with the oracles required (75 on 16 November); integration: `class_factory_fixpoint` 7 of 13, `compiler_check_corpus` 2 of 11, `interned_gc` 2 of 3 (948 s), `it_5` (11 tests) does not finish in hours | 248 | server-e2e-db; the memo tests wait on analysis-performance |
| Execution (`tcl-codegen`, `tcl-vm`, engines, `tcl-cshim`, `tcl-spec-hooks`) | 212 of 5,450 at 04:34 on 18 November with every oracle required (the same set without the flags); earlier about 242, after 51 compiler-only tests in `tcl-codegen`'s test crate moved to dataflow-optimiser (23) and values (28) | 5,485 | execution; `live-inlining` for the splice of pack reference bodies (off) |
| `runtime/rust` (its own workspace) | 37 at 05:42 on 18 November with every oracle required; was 38 and 41 | 2,727 | execution |
| Tooling (17 November, 16:00: `tcl-cli` 40, `tcl-spectcl` 23, `tcl-diagram` 13, `tcl-explorer` 13, re-measured 18 November 03:40: `tcl-cli` 36, `tcl-spectcl` 22, `tcl-explorer` 12, `tcl-irules` 1, `tcl-mcp` 1, 72 in all of 4,247, and at 04:47 with every oracle required and `tcl-diagram` counted, 85 of 4,283 with nothing newly failing; re-measured 08:00 on 18 November after the collector, oracle flags set: `tcl-cli` 37 of 281, `tcl-spectcl` 22 of 625, `tcl-diagram` 13 of 36, `tcl-explorer` 11 of 142, `tcl-mcp` 1 of 146, `tcl-irules` 1 of 104, the rest passing (list in `lists/irules-registry-tooling-failing-2026-11-18-0800.txt`); earlier: `tcl-mcp` 3, `tcl-irules` 0 at 19:28, `tcl-spec-studio` 1, `tcl-sslictcl` 0, `tcl-registry` 0; plus 4 rule-loader tests in `tcl-compiler`, now this area's to fix) | 93 | | irules-registry-tooling |
| F5 crates (08:00 on 18 November: `tcl-irule-test` 27 of 61, `f5-xc` 10 of 57, `bigip-report-gen` 2 of 124, `f5-cli` 2 of 185, the `tcl-bigip` crates and `tcl-f5mku` passing; `tcl-irule-test`'s 27 are four causes, 25 of them one: the simulator's authored string and name model, with execution; `tcl-irule-test` 27 of 61, `f5-xc` 11 of 57, `bigip-report-gen` 5 of 126, `f5-cli` 2 of 185, `tcl-bigip` 0 of 362, `tcl-bigip-io` 0 of 28, `tcl-bigip-query` 0 of 179, `tcl-f5mku` 0 of 6) | 45 | 1,004 | irules-registry-tooling; the 29 simulator refusals with execution; the `f5-xc` and report causes with taint |
| F5 crates (first baseline, 17 November: `tcl-irule-test` 27 of 61, `f5-xc` 11 of 57, `bigip-report-gen` 5 of 126, `f5-cli` 2 of 185, `tcl-bigip` 1 of 362, `tcl-bigip-io` 0 of 28, `tcl-bigip-query` 0 of 179, `tcl-f5mku` 0 of 6) | 46 | 1,004 | irules-registry-tooling; the 29 simulator refusals with execution |
| Server end to end, `irules`, `spec_packs`, `sslictcl`, `jim` groups (within the server row above) | 26 | 131 | irules-registry-tooling |
| `tcl-lexer`, `tcl-syntax`, `tcl-core-types`, `tcl-dialect` | 0 | 2,005 | no session; the coordinator rules |
| `xtask` (39 drift gates; 39 of 39 reported by four sessions' pushes between 04:26 and 04:47) | 0 | | coordinator |

Compiler suite by owning session (counts overlap the first row): analyser and binding (walk) is the critical path; class and object facts (new, about 50 class-factory tests plus method-body and lenient-environment facts); diagnostics about 440; dataflow and optimiser; taint and iRules checks about 300; value transfers, escape, shimmer and types 349.

Largest open causes, in order of tests blocked: walk facts the values and taint areas wait on (a list command over an unproved value, constructed `uplevel`, scope declarations inside loop bodies, a statement after a proved error); iRules handler bodies reaching SSA, taint and folding (handler store landed, sanitiser colours and fixtures to follow); code in bodies the analysis never entered (method bodies, iApp and tmsh procedures); the variable-link half of the `return`/`set` selection patch (the `return` half landed in `a4e9d10e`); the lenient `tcl` environment's display facts.

## Coordinator rulings awaiting the owner's review, 16 November 2026

Made so sessions were not stalled; each can be overruled.

- **Recovered tail.** The proving walk does not enter commands recovered after an unterminated delimiter. The tail is an editor tier: display facts from written words plus the registry; diagnostics limited to registry-only arity, subcommand and option errors on a single literal bareword head the reached prefix does not rebind; no flow, existence, type or taint diagnostic and no edit-producing consumer there.
- **Bytecode target.** Structured `if` / `while` / static `eval` are lowered under the bytecode target as on `origin/rust`, with the selected compiler's original vector kept on the statement for native emission, instead of teaching the escape summary and both inliners to read a control plan off a call.
- **`return` / `set` selection.** Both halves are on `work`: the `return` half (`a4e9d10e`) and the variable-link half (`92c87dfc`), the second with one named, owned regression (a unit-scope seed, analyser session).
- **Diagnostics.** A variable defined only in the body of a possibly-empty loop is silent; a standalone document's global frame is open except for what the document itself proves; the unreached-site `proc` fallback stays restricted to child-interpreter scripts.
- **Taint.** Hosted metadata may supply getter colours and sanitiser transforms to the taint diagnostic only; each F5 claim has a BIG-IP check.
- **F5.** An unpinned hook is still told 8.4 for F5 profiles (the F5-only rule read as about evaluation); procedure bodies under `f5-iapps` and `f5-tmsh` are entered for a braced body only.
- **Common AOT plan.** Direct-body and constant-store proofs use the token-owned trace check, as the call decision does; a traced procedure or variable must still decline.
- **Summaries.** A binding at the call's execution point decides a global-write summary; fixtures that relied on an installer nobody calls now call it, with one row kept for the as-written shape.
- **Tooling.** Code that asks whether text is one complete command uses the checked segmenter; a supplied analysis input stays exact and the supplier resolves it once for unit and analysis; a directive that cannot be read selects nothing.
- **References.** Callback selectors in unentered method bodies may be reported as read-only reference spans; rename keeps them as a hazard.
- **Server and database (16 November).** Per-body incremental analysis is restored, not the memo tests re-scoped: an edit inside one body re-analyses that body. A position past the end of a line is clamped to the line's length, as LSP 3.17 says. Completion inside `namespace eval` and inside a namespace's procedures writes a global as `$::name`. The IRULE1005/1006 collect-bootstrap quick fix may be offered from conditional advice as a single, not-preferred action, never in fix-all. In a recovered tail, a procedure the reached prefix declares and does not rebind is checked for arity like a registry head. The unassigned `tcl-lsp-db` groups go to the server and database session; a compiler fact goes to its owner with the smallest fixture.
- **Rulings of 17 November, made so the new sessions do not start blocked.**
  - *Stock object types.* A supplied document with no host entry runs in a fresh interpreter that holds only the release's own object types, whose conversion hooks run no script. A list or numeric command over a value of unknown contents therefore does not withdraw the command world there. The premise ends at `load`, at a `package require` the walk cannot prove is script-only, and at any command the walk cannot name. The nineteen tests that state the opposite move to a host-entry fixture and keep their assertion there (`handover-analyser-binding-stock-object-types.patch`).
  - *Receiver methods never called.* An uncalled TclOO, snit or itcl method body is analysed in the end-of-load world for diagnostics and display only: a relative head resolves through the object namespace, then `::oo::Helpers`, then `::`; the entry is refused when the document can put a command into a receiver namespace. No rewrite, fold or rename reads those facts. The class-facts area drafts it; the analyser area reviews it.
  - *File-level W210.* A read at file level of a name nothing earlier bound still warns: the fresh interpreter's global frame holds the startup variables and what the document set. It goes silent only after a command whose effects the walk cannot bound. No wide expectation change.
  - *Recovered-tail procedures.* `7a1d1983` (a procedure declared in the recovered tail recorded through the unreached-site fallback) is reverted if the recovery outline and tail tests stay green without it: the outline comes from written words in `tcl-lsp-core`.
  - *Trace check in the common AOT plan.* The token-owned trace check lands with its two declining tests even though it turns no test green today.
  - *Row-level pack notices.* The loader issues a row subject (a kind that offers no did-you-mean fix); the server does not fall back to the recorded line.
  - *Blocks two levels down in a declaration document.* The shared source structure in `tcl-lsp-core` is the LSP features area's change; the tooling area supplies the fixtures.
  - *Conditional advice with an action.* IRULE1005 and IRULE1006 stay conditional advice and gain an action subject, so the server can offer the bootstrap fix as a single, not-preferred action.
  - *Cross-dialect taint fixtures.* A shell or network sink fed by an iRules getter stays as written: a name catalogued in any dialect keeps its catalogued taint semantics under a Tcl release. A fixture that calls a command no dialect catalogues (`regex::quote`) is corrected to one that exists, with the reason in the test.
  - *Type-table entries.* A qualified scalar (`::ns::x`) and an array element with a literal key (`a(k)`) are places and get entries under the shared naming owner's place identity; a computed element key gets none.
  - *Performance memo and `Rebound`.* A registry-words memo may stay on the finished analysis result if it returns exactly what the recomputation returned. `RealmBinding` does not stop answering `Rebound` for unreached sites as a performance change; an answer change goes through the analyser area with tests.
  - *Per-body incremental analysis* is restored by the analysis-performance area, with the analyser area reviewing how an isolated body carries or reissues its naming receipts.
  - *Semantic tokens* move from the coordinator to the LSP features area.
  - *The naming owner has no session.* `tcl-syntax::naming`, `tcl-lexer` and `xtask` are ruled on by the coordinator. A session that needs a change there makes it as one small separate commit with the tclsh oracle in the test, runs the `tcl-syntax` and `tcl-lexer` suites, `make xtask-gates` and the whole `tcl-compiler` suite against its baseline, and tells the analyser area before pushing.
  - *Backslash in a braced word of hosted source.* A braced, non-expanded word with no backslash-newline is a literal unit whose content is its bytes, backslashes included (tclsh 8.4.20 to 9.1.0 print `4` for `string length {a\\b}`); F5 units follow the 8.4 rule, with a device check added beside #2151. The taint area makes the change in `vendor_source_literal_units`; quoted and bare words with a backslash are not widened.
  - *Pack reference bodies under a live native entry* (owner, 17 November: restore live inlining). The VM's own compile inlines no pack reference body today. A spliced command's native selection site keeps the body's own source image and offset, so native replay cannot find its bytes once the body is rebased into the caller (this refuses even a body the splice renames nothing in); a parameterised splice also renames the body's variables while replay reads the original bytes. The `live-inlining` session restores it in two steps: rebase a spliced command's allocation site onto the caller's image, then make native replay of a spliced command read the renamed variables. The three `codegen_stamps` tests then pass on the live path as written, and the `spliced_bodies` run tests assert whether their site was inlined. Until it lands such a site stays a plain call, never half-admitted. The interim test-only VM entry ruled earlier is withdrawn.
  - *Index files run in a procedure frame that holds `dir`* (#832). C Tcl evaluates a `tclIndex` inside `auto_load_index` and a `pkgIndex.tcl` inside `tclPkgUnknown`, each with a local `dir`. Read as a fresh-interpreter document, the first `$dir` is a proved error and every later entry is unreached, so only the first name was indexed. The caller of an index survey supplies an entry fact (a procedure frame holding `dir`, with the directory as its value when known); the compiler never infers it from a file name, and an ordinary document never gets it. The tk-oo area makes both edits as announced commits; the analyser area may veto the entry fact's design.
  - *`oo::define` on a class the document does not declare.* Alone, the document has no such class (tclsh 8.6.18 to 9.1.0: `::C does not refer to an object`), so `all_classes` holds none on a pinned release (`missing_class_source_cannot_publish_native_definition_stubs` stays as written). With the declaring file sourced first, the members reach that class, so the member changes are recorded in a separate advisory collection of external class contributions, which only the workspace index merges with a document that declares the class (`workspace_index::tests::class_dispatch::*`). No proof consumer reads a contribution directly. The class-facts area implements it; the LSP features area reads it.
  - *A structural assertion with no oracle behind it* (`argument_substitution_mutation_keeps_entered_token_then_deopts_at_next_command`): the entered-command marker on the `string` head push is replaced by the behaviour it guarded, taken from tclsh 8.6 to 9.1: what an in-flight `string equal -nocase [mutate] X` and the next command print when `[mutate]` rebinds the subcommand's target or the ensemble map.
  - *A pin change from inside a native command* is not a host error, and it governs the commands that run after it in the same evaluation. The pin installs at the next command boundary; at that moment the context held by each entered operation of the interpreter is advanced by a sanctioned re-issue (as `authorised_generation` does for observed inputs), and each running function is checked against its manifest under the new context: one that fits carries on compiled, one that does not finishes plain. Only that path may advance a captured context; the command that called `pin_context` finishes under the context it entered with (`a_running_function_is_checked_against_its_manifest_when_the_pin_changes` stands).
  - *Exposures accepted with the stock-object-type rule* (`ae7b3871`: fixed 39). Twelve of the nineteen contradicting tests moved to a host-entry fixture. Seven stayed, because each expectation holds in a fresh interpreter and was green only while the withdrawn world hid a defect elsewhere; they are red, owned, and not counted as new: diagnostics 3 (W210 after a nested unknown command, a false W242), dataflow 1 (a `try` handler inside a `for` body folds to the store before the body: a miscompile, taken first), values 1 (`cu_top_level_eval_body_escapes_via_cu_map`), analysis-performance 2 (`phi_undef_memo` stage budgets, now that the walk reaches every conditional command). An embedding that registers its own native commands (`host_extensible_command_table`) is a host entry and ends the premise.
  - *`global` at level 0 declares nothing new.* In `eval {if 1 {global tg; incr tg}}` at top level, `tg` is the cell a plain top-level variable already is (tclsh 8.5.19 to 9.1.0 print `1 1 0` for the value, `$::tg` and `info level`), so escape analysis tags it Local. `cu_top_level_eval_body_escapes_via_cu_map` asserted Frame only through the withdrawn world's fallback; that one assertion changes, its `::p` half and key assertion stay.
  - *Tests in `tcl-codegen`'s test crate that exercise only compiler code* belong to the compiler area they exercise: `it_3 optimiser_codegen_residual` (23) to dataflow-optimiser, `it_2 compiler_analysis_residual` (28) to values.
  - *A constant into an expression operand (O100).* For a value the walk proves is still a source literal at the read, the numeric reading is a function of its string on every C Tcl release: tclsh 8.4.20 to 9.1.0 print the same answer for `expr {$a + 1}` whatever read the literal first (`format %f`, `format %e`, `lsort -real`, `binary format d`, `string is double`, `incr a 0`). The fold is licensed there, read with the unit's own number grammar (`010` is 8 before Tcl 9 and 10 from it). F5 units stay declined until a device check answers. The lattice's strictness is otherwise unchanged.
  - *Built-in object methods in instance completion.* Every TclOO object answers `destroy` (tclsh 8.6.18 to 9.1.0: `info object methods $d -all` lists it), so instance completion on a release profile offers the family's exported any-object built-ins from the registry's `DefinitionBodyGrammar::builtin_object_methods`, unless the class unexports or deletes one. The three completion tests that pinned a list without `destroy` gain it.
  - *F5 handler and rule-procedure body facts* (a `when` body's stores and reads, a rule's own procedure called from a handler or the rule's top level) are the taint area's, wherever they surface (values witnesses, document symbols, hover); the tooling area keeps the rule loader's declaration parsing.
  - *An overlay whose packs are not installed.* The analysis abstains: a typed `OverlayMiss`, no unit, no findings, and no W123 for a command a pack may be about to define (`an_uninstalled_overlay_yields_no_unit_and_no_findings` stands; `the_analysis_reads_the_packs_once_they_install` asserts the unavailable state before install instead of a W123). tclsh cannot decide this; it is a design decision. It is not silent: the server publishes one ERROR diagnostic at 0:0, `ANALYSIS_CONTEXT_UNAVAILABLE`, carrying the miss (`report_publication_retains_unavailable_generation_status`). Semantic tokens alone do not abstain: highlighting advises from the plain registry for a miss and is pulled again when the packs arrive (`the_token_query_reads_the_plain_registry_for_a_miss`; LSP features area).
  - *Live inlining landed and is switched off again until a spliced call cannot be told from a real one* (`eb05b014`, `a18287c8`; off in `97e7f8d5`). The VM's live compile can splice pack reference bodies, with and without parameters, and results and messages match tclsh 8.4 to 9.1 for six shapes. Two observable differences remain, and both must go before it is switched back on. (1) An error raised inside a spliced body shows the renamed text in `errorInfo` (`expr {$__inline_1__x * 2}`), has no callee frame and no errorstack CALL entry, where tclsh shows the definition's text, `(procedure "vdouble" line 1)`, `invoked from within "vdouble $n"` and `CALL {vdouble abc}`. (2) The splice's renamed locals are visible in the caller's frame: `proc caller2 {n} {vdouble $n; info locals}` gives `__inline_1__x n` where tclsh gives `n`, and likewise `info vars` and a later callee's `uplevel 1 {info locals}`; a caller that reaches such a name itself would collide. The gate is the differential test, which compares `errorInfo`, `errorCode`, the errorstack and frame introspection with tclsh on every release. Measured on `origin/rust` (`3475cff4`): both differences shipped there (it lost the callee frame and gave the caller's line as 2). On `work` nothing of the kind ships: the live import is off, a release unit's procedures are not adopted by a VM, and `inlining::inline_module` has only test callers. Separately, the VM records `-errorstack INNER` as the source command where tclsh (and `rust`) record the instruction: a regression, execution area. Also open: the release-unit splice count in nested contexts (dataflow area), and bodies with `if`, `while` or `foreach` on the live path (the owner's to change).
  - *A second session in command binding* is deferred until the presentation work is done; the items stay with the analyser area.
  - *A handler store gives the strict lattice no constant.* A handler body is advice, so `when HTTP_REQUEST {set x 1; …}` defines `x` while `sccp.values` stays Overdefined; the literal is recorded in the unit's semantic facts, which only diagnostics and display read. No optimiser gate and no third lattice. The values area's `f5-irules` witnesses take a per-dialect expectation.
  - *Live inlining design.* Every splice local is an anonymous slot (as `foreach` temporaries are in tclsh), and on any failed guard or abnormal exit inside a splice the VM drops it and invokes the original call as an ordinary command, with the call's words evaluated once. Only a body proved re-executable from its start is spliced; the proof comes from the registry's declared effects. Emulating the callee's frame in place is not started; it would only widen which bodies splice.
  - *The F5 crates have an owner.* `tcl-bigip`, `tcl-bigip-io`, `tcl-bigip-query`, `tcl-f5mku`, `f5-xc`, `bigip-report-gen`, `tcl-irule-test` and `f5-cli` belonged to no area; they are the tooling area's. The iRule simulator's refusal under `f5-irules` (`list-assignment invocation grammar is not selected`: 27 `tcl-irule-test` and 2 `f5-cli` tests) is the execution area's.
  - *Trust ends where an unknown command runs, not for the whole module.* A statement that has finished before the unknown command can run keeps its constants: textual order at top level outside loops; in a loop body or a procedure that can be entered again, only where the walk proves the statement is not reached again afterwards. What the unknown head can do follows the #2427 ruling: a bare undefined command under the stock `unknown` with no autoload entry in view raises `invalid command name` and does nothing else, so nothing loses trust and what follows it is unreached; an unbounded one (an autoload entry in view, a redefined `unknown`, a host entry) makes everything that can execute after it untrusted, including a later `set`. Each fixture says which case it is. The dataflow area makes its scan flow-sensitive; the same over-wide untrust after a top-level proved error is the analyser area's.
  - *`crossFileResolution`* (a first ruling of 17:00 UTC that let the setting resolve calls under a pinned release was withdrawn at 17:50; it contradicted the contract). The contract decides it: `docs/design/contracts/command-resolution.md` and `naming.consumer.original-workspace-diagnostic-refinement` say workspace reporting candidates are replayed only where `AnalysisResult::allows_lexical_declaration_advice` selects Logical compatibility; under a pinned release or a hosted profile a call the release proves absent stays unresolved despite a matching workspace procedure or the opt-in setting, because indexed source does not prove loading (`original_workspace_w123_preserves_native_absence_with_project_matching` stands). So the setting applies under the lenient `tcl` environment only. The server tests that named a release while expecting the setting to resolve a bare call move to `tcl` or link their files with a proved `source`, assertions unchanged. A coordinator ruling on a consumer's contract is checked against `docs/design/contracts/` first.
  - *A constant-folded `if` is O112's, not O107's.* The three tests that want the dead arm gone assert on the rewritten source; only `rch_constant_false_guard_is_constant_branch_not_o107` names a code, and it stands. Where O112 rewrites the enclosing `if`, O107 is not reported for its arm; where O112 declines the shape, O107 on the dead arm is the removal. A plain `if {0} { … }` with no `else` is O112's whole; if O112 declines it, that is the defect. I230 stays the diagnostic on every such branch.
  - *No session pushes past a failing gate it did not cause.* It reports the gate with priority and waits, or fixes the row. (`owner-resolution` failed for an hour on `describe_variable_collision` after a rename commit moved the declaration; `562df616` repointed the row.)
  - *The rule loader's declarations are an inventory, not an execution.* A top-level `when` or rule `proc` has no proved execution target and Unknown native admission (the `rule_declaration` tests stand); a hosted entry gives the handler body advisory facts only. Taint's hosted-lookup fix delivers handler facts as advice on the deferred body.
  - *O100's partial expression path is not built out.* It is unreachable for three independent reasons; the dead branch goes. The row `prop_assign_expr_o100_keeps_expr_wrapper_when_partly_constant` is re-pointed at O102 (a written-out literal is O102's by the KCS page) and kept, red if nothing yet produces `3 + $y`.
  - *The four red narrowing rows in `core_analyses` are not a regression.* `591dea33` rewrote them to the diagnostics verdicts and they have been red since; the product half is dataflow's.
  - **Owner decisions of 17 November, 19:50 UTC.** *Namespace variable rename:* the contract is amended, narrowly. A computed variable name blocks a rename only when it could spell the old or the new name; the exclusion is a compiler fact (an absolute written namespace prefix that diverges from the target's path, or a fully written final component that differs from its tail), proved against both names; every other computed name stays a barrier; an excluded site is neither edited nor counted as covered; custom variable resolvers are out of scope. tclsh 8.4.20 and 9.0.4: `set ::other::$n 2` with `n` as `::mypkg::version` creates `::other::mypkg::version`. LSP features drafts, analyser-binding reviews. *Minifier naming passes:* the forty expectations are retired, no planner now; any code-size loss is measured and tracked as its own item to fix.
  - **Owner direction of 17 November, 19:55 UTC: the remaining questions take the most correct answer; fast mode is dropped.** The coordinator's answers:
    - *A command in a body the analysis did not enter.* Rename-grade code never reads a descriptor by spelling. The compiler publishes an entry-independent binding: "if this command runs, under every entry the workspace can produce, its head names descriptor D", a proof about binding, not execution. It needs a written literal head; the same answer from every command world between the body becoming callable and the end of load, resolved from the body's own namespace; no unknown or computed command that could rebind the name, at load or anywhere in the body; and, for a self dispatch, a complete class member set. Absent otherwise, and edit consumers then refuse as before. Execution-proof diagnostics never read it. The refactors and member rename use it for edits confined to the body; call hierarchy, a listing, reads it too. Analyser-binding owns the design, class-facts writes it, LSP features takes the consumers.
    - *The same, as designed by analyser-binding (21:56 UTC) and accepted.* It lives in `command_binding`: the generic entry is the deferred-body walk under a new purpose (formals unknown, caller frame opaque, the post-load world); the binding is `SourceCommandBindings::entry_independent_binding(offset)`, answering only where the site was not entered and never feeding execution-proof diagnostics. The conditions are stricter than first ruled: the window runs from the body becoming callable for ever, so load must end in a closed world and no body or callback anywhere in the document may hold a written, computed or unknown rebinding of the head's slots; every lookup input (the namespace's path and `unknown` handler, each slot on the lookup path, import links) is stable; `my m` needs every subclass, mixin, filter and per-object method known and no `unknown` method; a command inside `uplevel`, `namespace eval` or `interp eval` answers only where that context is written and literal. A relative head in a TclOO method body resolves instance namespace, its path (`::oo::Helpers`), then `::`, and answers when nothing in the document can put that name into an instance namespace (written names put exactly those names; a computed one refuses every relative head) and the helper and global slots are stable. Snit and Itcl bodies get no answer until their lookup is written down with oracle rows. Landing: analyser-binding the inventory and query, class-facts the self-dispatch arm, LSP features the consumers.
    - *Live inlining.* It continues to full fidelity and stays off until `live_differential` is identical to tclsh 8.4 to 9.1. The standing ruling on structured control is narrowed for the reading of a reference body only: a structured-control command whose head the live entry binds to the release's builtin is read as structured control there, as tclsh 8.5 to 9.1 compile it, under the same guard as every other bound command in the range and only when the whole body passes the re-executable proof. 8.4 splices nothing. Structured control elsewhere under a live entry is unchanged until tclsh evidence says otherwise.
    - *`crossFileResolution` under a pinned release.* No change. A file's presence in the workspace is not evidence that it is loaded; a pinned release is the proof environment, and cross-file calls are proved there through `source`, `package require` and index files, which the analysis follows. The setting keeps applying under the lenient `tcl` environment, as the contract says.
  - *Whether an `expr` may be run again is a per-site proof, not registry data.* The predicate sits beside `ExpressionMathBindings`: braced original, no command substitution, every function resolved to one proved target whose effects are read from the registry, and every operand a plain scalar read of a splice local. A read of a variable anyone else can name declines, because a read trace would fire twice when the splice is dropped and the call re-invoked.
  - *A script held in a variable is walked when the strict lattice proves its value.* `eval $test` (and the script words of `uplevel` and `namespace eval`) is walked as the literal script where every reaching value is one proved constant, in the eval's own frame and namespace; a proved finite set of constants (a `foreach` over a literal list) is walked member by member with the effects joined as may-effects. The advisory lattice never licenses it; anything else stays an unknown script. Found by bisecting the clay corpus (#1655): `set has($flag) [eval $test]` left the command world unproved, so no class was recorded. The Tk and TclOO session writes it, analyser-binding reviews.
  - *Live inlining may be switched on* (23:52 UTC, 17 November). With the switch on locally the live differential is identical to tclsh 8.4 to 9.1 on results, `errorInfo`, `errorCode`, `-errorstack`, frame introspection, colliding names, command traces and read traces, and 8.4 splices nothing: the owner's condition. `info cmdcount` is not a condition (the VM implements it on no path; execution's item), and a call word with an effect stays a call, which is correct; evaluating it once inside a splice is a later widening. The switch goes on in a commit of its own after a full measurement with it on shows no new failure against the same run with it off, with clippy and all 38 gates green.
  - *Server memory growth, #2543* (18 November, 02:00 UTC). The growth is in the fallback lattice tier, keyed by a script whose hash includes heap addresses and per-build ids, so no key recurs across builds. A memo returns exactly what the code it replaces returns, and restoring a cached fallback unit is knowingly less precise than a fresh build, so scope-free keys with rebinding are not used there. The lowered module is memoised by the value of all its lowering inputs, so an unchanged document under a revisited configuration gets the same module objects; a test varies each input alone, and everything that issues an id after lowering is checked. That holds only inside the LRU: a second bounding test with eviction churn must plateau, and if it does not, the keys and memos of dead modules are reclaimed as a second step. analysis-performance writes it; the `server` issue session supplies the tests and reviews. Measured 04:05 UTC: the module memo alone halves the growth under eviction churn (contexts and lattice keys 586 and 1,045 without, 311 and 563 with, after 24 rounds) but does not plateau, and its global LRU fills with per-edit modules that can never hit again. So the two steps land together: entries keyed by a document's superseded source are dropped when the document moves on, and dead modules' keys and memos are reclaimed. Allocation identity of a module is an implementation detail: a test that asserted two builds own distinct modules is re-pointed at "the solve uses only ids its own module owns". No cache size is tuned to a test. Measured 05:59 UTC on 18 November (70 documents under two alternating configurations, contexts and lattice keys): without the change 140/280 after round 1 and 586/1,045 after round 24, still rising; module memo with a global LRU 311/563, still rising; module memo held per document (the text is read inside the query, so an edit re-executes the document's one entry and the superseded module is dropped) 140/280 from round 2 to round 24, which is the live set. Its capacity is the existing per-configuration unit memo's. That is pushed for review. `edit_session_memory_growth_plateaus` fails with and without it on a byte budget that varies run to run, so it is rewritten onto interned-slot counts under a bound derived from the live count per revision and the collector's window, after checking that the counts themselves repeat exactly for the same edit script; counts that do not repeat are a finding to name first. Measured 11:14 UTC on 18 November with the server session's driver (40 documents, 200 rounds of pack churn, trimmed heap): before, contexts 316 and lattice keys 803 at round 60, 4.04 GB, +9.5 MB per round; `ac289446`, 219 and 515 at round 200, 2.88 GB, +4.8 MB; `8febb23f`, 64 and 166, 2.45 GB, +2.7 MB, the interned counts flat from round 125. `2a026629` then ties the retained table to the database and evicts one entry at the cap. The remaining 2.7 MB per round lies outside the interned and memo population and is being attributed by the server issue session; the issue stays open.
  - *A profile flip moves one axis whole; the engine is the host's own call* (18 November, 05:25 UTC; replaces the 03:45 ruling, which overturned a written design, and corrects the 04:25 text, which put the expression language on the wrong axis). `docs/design/compiler/evaluated-tcl-semantics.md` states that physical engine, logical invocation dialect, source grammar and command availability are independent inputs and that a missing axis never borrows the other. So `set_dialect_profile` moves the logical axis only and neither re-pins nor checks the engine; `set_native_engine_profile` is the host's explicit engine call; the tests asserting that independence stand. A logical-only flip moves the command-surface filter and the invocation policy of ordinary commands, recompiles cached bodies and rejects continuations from the old state. It does not move the expression language: `tcl-registry`'s `expression_function_dispatch` and `compilation_expression_function_dispatch` state that a `Native(point)` expression policy is the engine's own (point, policy and native syntax must all be the engine's) and that a missing or foreign logical policy remains unavailable. A dialect that differs from the engine evaluates expressions only through installed authored providers (parser, numerics, functions); with none, `expr` is refused whole, because one release's syntax on another's dispatch and numerics matches no interpreter. A release-to-release flip on a native emulator VM is therefore a whole-release move (engine first, then dialect, refused whole if the engine refuses), and a fresh tclsh of release R is the oracle for that operation only. A test that asks a logical-only flip for an engine-owned answer has a fixture that asked for the wrong operation; the three readers that take the expression language from the engine are right as written. State that survives a whole-release move and is of a kind the new engine does not have (a TclOO object after a move to 8.4) is refused by the host on use, as continuations from the old release are: no tclsh answers it, and the host does not invent one (07:10 UTC). The recompilation of a cached method body is tested where an oracle exists, between two releases that both have TclOO, or on a logical-only flip with an expression-free body.
  - *The iRule simulator runs on an authored string and name model, not a native one* (18 November, 06:30 UTC). 25 of the 27 failing `tcl-irule-test` tests refuse because F5 has no native string or name protocol. It keeps none: the owner's ruling that no Tcl core stands in for an F5 one holds on the native axis. The VM already has the other axis, `LogicalProviders` ("explicit simulation capability", with `names` as the authored name/string simulation, installed through `set_logical_name_provider`), which is how the owner's 8.4 expression rules for F5 units are already carried. The Event Orchestrator host is a simulator and installs the authored providers it simulates with; string access, the string cache origin and the coroutine publication name purpose answer from them under an F5 dialect, and stay unavailable where none is installed. The authored model takes 8.4's string and name rules, each assumption under a BIG-IP check (11, 23, 32), and simulator results remain advice. execution traces whether the host's installation or a reader is missing. `abs(077)` is 63 under the 8.4 expression ruling (tclsh 8.4), so 77 from the authored parser is a wrong answer. `lassign` gets an F5 invocation row in the registry as hosted advice under check 32; nothing is special-cased in the VM. Corrected 07:40 UTC after execution's trace: the simulator host states that it supplies a C9 engine and keeps the F5 source grammar and logical policies separate from it (`tcl-irule-test/src/live.rs`), so every value in that VM is physically the engine's and the engine's commands read it as such. The failure is an authored source-word provider sealing a word with a native 8.4 string protocol, a logical provider borrowing the native axis. Source words are sealed with the host engine's protocol; the authored 8.4 simulation owns how F5 source is read (word grammar, expression parse, quoting, numerics, name policy) and what its installed hooks compute (counted strings under check 11), not the physical representation. A physical name purpose is asked of the engine, a name policy of the installed authored provider. Selecting 8.4 algorithms value by value inside the C9 engine is refused as a hybrid. Where an engine-computed answer could differ from TMM the case goes to the BIG-IP checks. 11:10 UTC: sealing with the engine's protocol exposes that `NativeStringProtocol` also carries the escape syntax, and about fifteen readers check a word's lexer escapes against it. That fuses two of the design's four independent inputs, source grammar and physical engine. They are split: a source word's escape grammar is checked against the context's expected source grammar (the installed authored source-word provider, else the engine's own), and a value's representation tag is the engine's. execution owns the change, prototypes it on one failing test and reports the shape and numbers before the full sweep; it must measure nothing new outside the simulator. A string a rule later uses as a list is then parsed by the engine's 9.0 list rules, which goes to BIG-IP check 11.
  - *Two analyser items written by the `dataflow` issue session* (18 November, 08:10 UTC). Issue #2408 closes on all eight `interprocedural::transfer` tests; the two that wait on the analyser (a renamed procedure leaves the release's command mutations unchanged; a `namespace eval` that declares a procedure makes every body a dynamic-name barrier) are written by the `dataflow` issue session as announced commits, with analyser-binding reviewing before push and handing over its parked rename patch and diagnosis.
- **Naming gate.** Colon trims count as hand-written name handling; four `::` joins in `f5-cli` and `tcl-bigip` are listed as not Tcl names.

## Measured state, 14 November 2026

Measured at `775be44f` on one 4-core Linux host with `cargo nextest`, test profile `opt-level 1`, every test including the heavy tier.

| Scope | Result |
| --- | --- |
| `cargo check --workspace --all-targets` | Clean, no warnings. |
| Root workspace, all features, excluding `tcl-lsp-server`, `tcl-irule-test`, `f5-cli`, `tcl-fuzz`, `tcl-engine-wasm` | 31,569 run: 27,162 pass, 4,407 fail (one timeout, `tcl-spectcl::it_5 codegen_stamps::every_shape_of_inlined_body_answers_as_its_definition_does_at_every_site`, 1,200 s). |
| `tcl-lsp-server` unit and e2e | 2,690 run: 2,154 pass, 536 fail. |
| CI run 5309 (`ad0b2016`, light tier) | Lint and drift legs pass; all five `rust-tests-shard` legs fail. |
| `runtime/rust`, editors, WASM hosts | Not run in this pass. |

Failures by crate: `tcl-compiler` 2,666 of 13,074; `tcl-lsp-core` 862 of 4,887; `tcl-codegen` 326 of 1,531; `tcl-vm` 191 of 3,200; `tcl-lsp-db` 78 of 244; `tcl-cli` 60 of 288. `tcl-syntax` (936), `tcl-lexer` (820), `tcl-cmd-core`, `tcl-dialect` and `tcl-core-types` pass in full. About 2,930 of the 4,407 failing tests carry a name that exists on `rust`.

The dominant failure shape is an analysis that returns nothing where the test expects an answer (a diagnostic, fold, token role, reference or hover). Causes established:

- A profile with no `NativeNameProtocol` (`tcl`, every F5 profile, Jim before 0.84) takes the Logical path; a concrete release takes the Native path, which withholds an answer whenever a proof input is missing.
- One dynamic word in a command leaves its role set incomplete, and consumers then drop the whole command's roles.
- Fixtures built from the profile-less default registry no longer see an authored `proc` as a procedure.

Semantic tokens: 74 token tests failed in `tcl-lsp-core` and `tcl-lsp-db`, and 10 in the server e2e suite. At `df7dccbc`, 38 fail in `tcl-lsp-core` and 5 in the server e2e suite; no other `tcl-lsp-core`, `tcl-compiler` or `tcl-registry` test changed result. Faults fixed, all in the token walk unless marked:

- `registry_overrides` returned before its per-word schema queries when a dynamic word left the role set incomplete, so `switch $x {…}` lost its case list and `return -options $o` its option. An incomplete command now also takes display roles from its written spellings (`unset arr($i)`, a regexp pattern with a substitution, `uplevel $level {…}`).
- The case-list walk read the enclosing context's operand instead of the argument's own, so a top-level case list was never entered on a release profile.
- The shape-based option scan for a computed head (`$obj cfg -real 1 -- -literal`) had been removed.
- The `--` terminator and an inline definition member word (`oo::define C method …`, `self method`) had no colour.
- A command the analysis recorded no invocation for (inside a body it did not enter) had a plain head and no roles. An unrebound bareword there now reads the document's own descriptor.
- A SslicTcl or SpecTcl document's own grammar was not selected on its concrete core.
- A hosted iRules document's `when` event and top-level `proc` name had no reader.
- Regex source literals were read only on a Logical profile.
- A `my` call in a method body the analysis never entered had no class. The walk now carries the analysed class into its bodies.
- Fixtures: the regex-source tests and the tclsh 9.0 oracle built a dialect-blind standalone unit while naming `tcl9.0`; three sources read an unset `$s`, which raises before `regexp` runs.

Open token faults and their cause:

- Object handles, about 15 tests. A nested `[Class new]` word was typed only from a bounded construction proof; it is now a candidate of a class the unit declares, which types `set p [Pin new]` in a profiled unit. Still untyped: collections (`dict set Pins $k [Pin new]`), loop variables over them, widget paths and snit components. The 20 failing `object_types` tests in `tcl-compiler` build a standalone unit, whose class roster is empty (`class_roster.selected_result declared=0` under `TCL_LSP_TRACE_ORIGINAL_FACTORY_GUARDS`); they need a profiled fixture or a standalone roster.
- Receiver receipts (`semantic_tokens::receiver_source`, 7 tests) and snit or itcl implicit receivers (`$self helper`): the compiler answers only for a receiver its execution entered. Hover and definition share that lookup (`receiver_identity::method_at_command`).
- The four `large_file_*` promptness tests and `test_issue_898_default_library_modifier` in the server e2e suite.
- `st_irules_event_fallback_survives_generic_tcl_registry` contradicts `event_declarations_read_the_documents_own_registry`; one of the two expectations has to go.

The server e2e suite is not deterministic on this host: 14 tests that passed in one full run failed in the next and each passed again on rerun; `spec_packs::a_pack_added_after_startup_reloads_and_re_analyses_open_documents` passed one run in four alone on one thread.

Recorded `edit.tokens` (100 edits): 2.1.22 1.47 s and 2.1.24 2.87 s on `darwin-arm64`; 2.2.0 6.48 s on `linux-x86_64`. The platforms differ, so the last step is not a like-for-like comparison.

## Tokens, owner and tooling area, 15 November 2026

Crates: semantic tokens in `tcl-lsp-core` and `tcl-lsp-server`, `tcl-syntax::naming`, `tcl-lexer`, `tcl-registry`, `tcl-spectcl`, `tcl-irules`, the tooling crates and `xtask`. Measured on the same host at test profile `opt-level 1`.

Naming port. The compiler's own `::` tests, joins and prefix strips (60 files) now call `tcl_syntax::naming`; with the earlier ports of `tcl-cmd-core`, `tcl-codegen`, `tcl-vm`, `runtime/rust`, `tcl-runtime-api`, `tcl-registry`, `tcl-lsp-core` and `tcl-lsp-db`, no production crate outside the owner builds or splits a qualified name itself. The owner gained `is_absolute`, `is_absolute_bytes`, `unrooted_member_key` and `authored_namespace_hint_tail_bytes`. `cargo xtask owner-resolution` now counts, in every production file outside the owner, each string method given the literal `::` and each format template that only joins holes with `::`, and holds each file to the count in `docs/generated/naming-delimiters.md`: no site remains (44 in 20 files when the gate landed), and a new one fails the gate. The compiler's last sites call the owner (`scope_variable_key` names the analyser's flat scope-and-variable key, `::::x` for the root, in one place); SpecTcl, spec-studio and the registry name their hook, Rust-path and `rule::procedure` separators as constants owned by those formats; four matches in `f5-cli` and `tcl-bigip` join a report label, a configuration object key and a hash input, which are not Tcl names, and the gate lists and subtracts them.

First-paint semantic tokens. On this branch the server's coarse tier had become a structure-only analysis of the whole document, so the first response waited for it: 61 s on a cold 6,000-line file. It is now a *source shell* (`Analyser::source_shell`, `SourceAnalysisOptions::unentered`): the analysed document and its resolved input with no command interpreted. The token walk colours a command with no retained invocation from its written words and the document's registry: head (a qualified head split by `naming::written_command_tail`), subcommand, options, bodies, expressions, case lists, parameter lists, variable-name arguments, definition-body members, and the comments of every script region it enters. `tcl_lsp_core::semantic_tokens::coarse` and `coarse_range` are the entry points; the server's full and range handlers both serve them when the analysed read misses its 40 ms budget.

| Generated file, `tcl8.6` | Before | After |
| --- | --- | --- |
| 6,000 lines, first-paint tier | structure analysis 73 s + walk 29 s | shell 14 ms + walk 0.35 s, the same 16,806 tokens |
| 4,000 lines, structure-only analysis | 117 s | about 40 s |
| `large_file_first_semantic_tokens_response_is_prompt`, `large_file_range_semantic_tokens_response_is_prompt` | fail (61 s, timeout) | pass |

Two causes of the analysis cost were removed on the way; the rest belongs to the analysis-performance session:

- `SourceImage::document` copied the document at about 800 call sites and every later image equality compared whole documents. The lexer keeps the few most recent document images per thread, so a repeat request returns the same allocation.
- The realm's array-root and namespace-operand queries rebuilt the binding of every earlier command site per variable reference; they now read the realm's site memo.

Other token faults fixed in this pass:

- The written-word fallback for a command with no invocation asked the registry for an empty role set, so it coloured only the head. It now reads every display role, which also colours bodies the analysis did not enter in the analysed tier.
- A command at a site the interpretation never reached (a `[expr …]` inside `return` in an uncalled procedure) was treated as rebound and lost its colours and its expression. It now reads its descriptor unless the document itself rebinds that name; a site the interpretation dispatched and could not prove stays generic.
- A comment inside a body the analysis did not enter (an `if` arm of an uncalled procedure) had no token although the commands around it did.

Tests collapsed in the owner: 18 single-assertion tests of `normalise_var_name`, `normalise_qualified_name` and `qualify` became three table-driven tests with the same rows (53 tests to 38 in `naming.rs`).

Server end-to-end suite (16 November, 00:30 UTC, first measurement since the port): 1,651 run, 319 failing; the list is `docs/work/name-handling/lists/server-e2e-failing-2026-11-16.txt`. By module: diagnostics 38, tcloo_navigation 30, irules 24, rename_safety 21, recovery 18, definition 17, references 13, code_actions 12, spec_packs 11, rename 11, navigation 11, precision_review 10, editor_features 9, completion 8, issue945 8, issue1296_metaclass_chain 7, diagnostic_matrix 7, name_resolution 6, hover 6, and 47 more in smaller groups. No token or large-file test is among them. The gate crate: all 37 drift gates and its 381 tests pass (the catalogue-callers gate had been failing on `work`; only four gates were in the pre-push list, the guide now names `make xtask-gates`).

Token tiers (16 November, 08:30 UTC). Measured on the generated benchmark file under `tcl8.6` (test profile, `opt-level 1`), per 1,000 lines: structure-only analysis 1.6 s, full analysis 7.1 s, compilation unit 4.0 s, token walk 0.4 s; at 2,000 lines 3.0 s, 16.7 s, 9.3 s and 1.0 s. Tokens from the structure-only analysis with no unit were identical to those from the full analysis with the unit on that file, and identical with or without the diagnostic tier on all 138 checked-in samples (8 s of analysis against 24 s) once the walk read one fact for itself: a class name as a command head, which the full tier takes from its invocation list and the structure-only tier does not record (`OriginalTokenRoles::head_names_class`). `tokens_do_not_depend_on_the_analysis_tier` pins it over a spread of the samples. The unit changed the tokens of one sample (object handle classes). Not done, and the next step for analysed-token latency: the database's token queries (`semantic_tokens`, `semantic_tokens_project_for_inputs`) wait for `file_analysis_incremental` and the unit, 53 to 72 s on the 6,000-line file; a middle tier from a structure-only analysis with no unit would arrive in about 10 s. `file_project_source_facts` already runs that analysis for every project file and drops the result. Two cautions for whoever wires it: the full analysis is per-item incremental and cancellable at item boundaries, so after an edit it may be the cheaper of the two and the middle tier should serve only when the full one is not yet memoised; and the server's range convergence allows one refresh per document version, which a third tier has to respect. 

Token tests (15 November, 23:20 UTC): `tcl-lsp-core` library token tests 14 failing of 239; every `st_*` integration test and every server token and large-file end-to-end test passes. Since the 20:45 entry: a snit handle built with a computed instance name is typed from the written type word and the definer's grammar; in a vendor unit the vendor declaration row alone decides whether a procedure name is coloured (an F5 unit also lists it natively, by design of the authored 8.4 naming simulation); a written-word fallback in an iRules document no longer colours a procedure whose body is not braced; four residual tests were restated against tclsh (`binary encode base64` is a nested ensemble word, the diff test appends to `list` not `set`, the math-function test sets its variable, `when` is an event only in an iRules document). The 14 left: object collections and `lappend`/`foreach` element types (values session: `tcloo_dispatch_pattern_fixture`, `dict_for_loop_var…`), a class `variable` being one place across method bodies (analyser: `collection_dispatch…`, `dict_map_in_return…`), the lenient `tcl` environment (analyser: nine tests), class definition scripts (analyser: one), parameter traits through `return [set …]` (waits on the stored `return` selection patch: one). Build note: the compiler's own test crate has `tcl-lsp-core` as a dev-dependency, so a four-package `--lib` selection rebuilds it (about ten minutes) on every `tcl-lsp-core` edit; the token loop now selects `-p tcl-lsp-core` alone. Earlier entry (20:45 UTC): `tcl-lsp-core` library token tests 16 failing of 239 (22, 26, then 38 before that); whole library suite 551 of 3,642, fixed 4 and new 0 on the last batch. Landed: the display scans (loop-variable handles, snit `install`/`installhull` components, bare-word constructors) and the receiver grammar of an analysed member body now run under a pinned release and accept the canonical class record (`source_class`) as well as the logical one, so snit `$self` and component dispatch colour; an aliased constructor (`interp alias {} make {} C new; [make] ping`) is no longer refused by a word count taken from the written call; five fixtures now run on tclsh (two widget fixtures and four snit fixtures load their package, the `switch` fixture escaped a brace that made it `missing close-brace` on every release, the cross-file constructor test passes the caller's analysis and the library's class cards as the project query does). The four `is_number_literal` tests duplicated `tcl_syntax::number`'s own and are gone with the wrapper. Open, each with its owner: object collections and the instance-variable handle of a bare snit constructor (dataflow: `collection_dispatch…`, `dict_for_loop_var…`, `dict_map_in_return…`, `tcloo_dispatch_pattern_fixture`, `snit_bare_constructor…`, `project_collection_receiver…`); the lenient `tcl` environment records no display-grade classes, instances or package loads (analyser: the `original_*`, `selected_source_token_tests`, `member_variable_colours…`, `conditional_named_instance…`, `original_registry_and_collection_receivers…` tests); an ordinary command in a class definition script has no proved target (analyser: `original_definition_colours_use_genuine_wrappers…`); parameter traits for `return [set ${v}($k)]` (diagnostics: `user_proc_dynamic_name_read_args_highlight`); every F5 procedure is listed in the native declaration list as well as the vendor one (tooling, rule loader: `original_vendor_token_roles…`). Coordinator rulings made without the owner, to review: an unpinned hook is still told 8.4 for F5 profiles (the F5-only rule read as about evaluation); the CLI's WASM native tier goes through a live native entry and the WASM `proc` selector, not through lowering changes for authored simulations; hosted metadata may supply sanitiser colours to taint diagnostics only; `fb83bbef` (handler literal store) may be cherry-picked from `issues/irules` to `work` by the taint session, the later layers not; tooling code that asks whether text is one complete command uses the checked segmenter. Earlier snapshot: `tcl-lsp-core` library token tests 26 failing (38 at the last snapshot), residual `st_*` tests 4 (6); server token and large-file e2e 2 of 105 (9). `tcl-compiler` and `tcl-irules`: 13,191 run, 2,579 failing, none new.

Open:

- The two `large_file_*converges*` tests wait up to 30 s for the analysed tier of a 600-line file; one or the other still times out from run to run until the analysis is faster. Their fixture read an unset `$s` inside an uncalled procedure, where no release proves the regex source; it now binds `s` at top level. `test_issue_898_default_library_modifier` is open: its fixture imported `msgcat::*` without requiring the package, which tclsh 8.6.18 and 9.0.4 reject, and now requires it; the remaining fault is that after any `namespace import` the analysis dispatches later heads without a proved target, so `[tcl::mathop::+ 1 2]` keeps generic colours. Alone, that command is coloured correctly in both tiers. It follows the analyser session's import item.
- What the first-paint tier does not colour until the analysed result arrives: user classes and object dispatch (`$obj method`, `my method`), a builtin the document rebinds, regex sources, format strings, `oo::define C method …` inline members, and the namespace split of an ensemble head such as `oo::class`.
- The analysed walk was super-linear (0.65 s, 2.2 s, 11 s at 1,000, 2,000 and 4,000 lines). With the procedure formals indexed once per walk and the performance session's query indexes it is 0.28 s, 0.70 s and 1.59 s, about 0.4 ms a line against 0.06 ms for the first-paint walk. The structure analysis under it takes 1.7 s, 3.6 s and 8.1 s at the same sizes.
- `tcl-irules` 15 (events are not lowered when an invalid command precedes them at top level; `pool $p` value flow; `while` and `serverside` bodies not walked), `tcl-registry` 9, `tcl-spectcl` 44 and the tooling crates are not yet worked.
- Object handles in collections, loop variables, widget paths and snit components, and the receiver-receipt token tests, as recorded above.
- An ordinary command inside a class definition script (`oo::class create C { if 1 {method m {} {…}} }`, also `proc` and `catch` there) is dispatched without a proved target, so its head stays generic and its body is not entered; tclsh 8.6.18 to 9.1.0 run it and define the method. Witness: `original_definition_colours_use_genuine_wrappers_and_clear_ordinary_bodies`, whose fixture now runs on tclsh (`self self {…}` and a bare `apply` of a lambda calling `method` both raise). For the analyser session: a non-member command in a definition script resolves through the definition namespace's path to the global command.

## Live inlining, 17 November 2026

Session `live-inlining`. **Switched off** (`tcl_codegen::compile_service::LIVE_REFERENCE_INLINING = false`, coordinator ruling): the splice is admitted and answers correctly, but an error inside a spliced body does not present as the called procedure's (below). The code and the relocation stay; the three `reference_bodies` tests fail again with their assertions unchanged until it is switched back on. The VM's own compile of a procedure body (`compile_procedure_bytes_target_with` under a live native entry) splices pack reference bodies when it is on; before this nothing was spliced on any production path (a release unit's procedures are never adopted by a VM).

**Status, 17 November late:** SpliceRange emission is in (46a0220d). Every live splice's body is bracketed as a range at a body-level statement (entry depth 0) and followed by the fallback call made from the evaluated words; execution's VM exit (4fb79b72) resumes there. With the switch on locally, `live_differential` is identical to tclsh 8.4 to 9.1, errors inside a spliced body included, as are execution traces set before the caller is compiled (kept as a call) or between two calls (the splice falls back and the trace runs once), and a read trace on the word's variable (kept as a call). The re-execution proof must also hold on the body as the caller's live entry lowers it: a redefined `::tcl::mathfunc::abs` stays a call there, and so (conservatively) do a built-in math function, which the live entry proves no target for, and `llength` on an unseen value, which it gives a host callback. Still before the switch goes on: `info cmdcount` (the VM does not implement it on any release: execution's), and `[incr n]` evaluated once in the spliced form (analyser-binding's trace-free-local proof).

- How: live sites are the calls whose binding proves one execution target that a pack backs with a Tcl body; eligibility is still decided on the definition read by a fresh interpreter of the release (`reference_inline_spec`, unchanged), the body is lowered again under the caller's live entry and must align statement for statement with that reading, and its commands' allocation sites are moved onto the caller's appended image (`command_binding::relocate_script`, `Arc::ptr_eq` origins only). A parameterised splice writes its renames into the body text (reads at their recorded spans, written names at their one literal word), lowers that text under the live entry and requires it to equal the IR rename of the body; a native replay then compiles the renamed text, as tclsh does the hand-inlined text.
- The VM's `ReferenceBody` claim check (`tcl-vm` `interp/compilation/binding_freshness.rs`) now sees real artefacts from a production path: the refused rows (no facts held, a forged backing, a live text that differs) are exercised through the live compile by `reference_bodies`.
- Decisions, not gaps: 8.4 splices nothing (it keeps running bytecode after a bound command changes, so a splice could not be refused); a body that runs a parameter as its command word stays a call on both paths. `args` bodies are spliced on both paths since today's base.
- Never half-admitted: a site stays a call when the caller runs outside the definition's namespace (the live entry resolves in the caller's), when the two readings differ (a body with `if`, `while`, `foreach` keeps those as calls under a live entry, by ruling, so it is not spliced live), when the text cannot be renamed exactly, and when the inlined function is not admitted by codegen (the caller is then compiled without inlining).
- Next (ruled, Option A): every splice local becomes an anonymous compiled slot (as tclsh's `temp` slots, never in `info locals`), the call's words are evaluated once into anonymous slots, and on any failed guard or non-OK completion inside a splice range the VM drops the range and invokes the call as an ordinary command (execution owns the range record and the VM half). Only a body proved re-executable from its start, from the registry's declared effects, is spliced. Known way to widen later, not started (for the owner to ask for): Option P, replaying a spliced command from its original text with a compile-only name-to-slot alias and emulating the callee's errorInfo frame.
- Done towards Option A (all under the switch): splice locals are anonymous slots, named at compile time only by prefixes no source name spells (`LocalVarTable::hide_names_with_prefixes`), so a caller's own `__inline_1__x`, written directly or through a computed name, is untouched and `info locals`, `info vars` and `uplevel 1 {info locals}` list only the caller's (rows in `live_differential`); the call's words are evaluated once, in order, into word slots `__inline_<k>__w<i>` (the command word first) before the body, and the formals are bound from those slots, so a dropped splice can invoke the very words; the re-execution proof (`command_binding::re_executable_body`, from the registry's declared effects) gates every live splice.
- Held, waiting on others: rows for a call word with an effect (`vupper [incr n]x`) stay calls, because the live entry proves no target for a call whose word writes a variable (a trace could rebind it); asked analyser-binding whether a body-local with no possible trace can be proved. Rows for `return -code`, `break`, `continue` and `error` with custom info are in `live_differential` (they waited for execution's 979fc62c, which made a failed procedure call's `-errorstack` `INNER` and 8.5's `return -code error` match tclsh). Their re-execution verdicts are asserted in `reference::tests` (`break`, `continue`: admitted; `return -code error`: `StateTransition`; `error`: `Callback`; `return -level 2`: `IncompleteRoles`).
- `expr` is decided at its site (coordinator ruling, 17 November): `ExpressionMathBindings::runs_only_its_arithmetic` (`tcl-compiler` `math_function_binding/closed_expression.rs`) admits a prepared braced expression that substitutes no command, calls only functions resolved to one registry implementation whose declared effects a re-run repeats, and reads only plain locals of the frame through one closed read each; `ReExecutionDecline::Expression` names the condition otherwise. Operands are not required to be proved numeric (`source_numeric_operands` proves known contents, which a formal never has); what (d) needs is that no trace can see the read, which an anonymous slot guarantees. With splicing on, `vthree`, `vdouble`, `vdef` and `vabs` splice; a rebound `::tcl::mathfunc::abs`, a command substitution and a traced global stay calls.
- Open for the owner: a body with `if`, `while`, `foreach` or `for` is not spliced live, because under a live entry structured control is kept as a call (standing ruling) and its bodies are then opaque to the rename and to eligibility. Fixture: pack `proc vif {x} {if {$x < 0} {set r neg} else {set r pos}}`, caller `proc caller {n} {vif $n}`; the release unit splices it, the live compile keeps it a call (`spliced_bodies::a_call_whose_body_is_a_branch_is_not_given_the_value_of_an_arm`).
- Why it is off: an error inside a live-spliced body presents differently from tclsh. For `proc vdouble {x} {expr {$x * 2}}; proc caller {n} {vdouble $n}; catch {caller abc}` tclsh's errorInfo reads `"expr {$x * 2}"`, then `(procedure "vdouble" line 1)`, then `invoked from within "vdouble $n"`, and 8.6 and later add `CALL {vdouble abc}` to `-errorstack`. The VM shows the renamed `"expr {$__inline_1__x * 2}"` and no `vdouble` frame. Result and message match. Gate for switching it back on: `live_differential` compares `errorInfo`, `errorCode`, `-errorstack` and `info errorstack` with tclsh 8.4 to 9.1. With the import off it passes. With it on, the only disagreements are the error rows of a spliced body (`vformat abc` on 8.5 to 9.1): the renamed text and no callee frame, as above. A VM gap owned by the execution area, separate from splicing: for `lindex` the `-errorstack` `INNER` entry is the source command where tclsh records `listIndexImm`, so the error row uses `format`, which neither compiles to its own instruction.
- Tests: `tcl-spectcl` it_5 `codegen_stamps`: the three `reference_bodies` tests pass with their assertions unchanged when the switch is on; every `spliced_bodies` run asserts how many definitions the live compile spliced (`Outcome::spliced`); `live_differential::each_shape_spliced_by_the_live_compile_answers_as_tclsh_does` compares seven shapes with tclsh 8.4 to 9.1, including an error raised inside a spliced body. Open: bodies with structured control are spliced by the release unit but not live; the splice matrix has no disagreement but fails its count (116 of 132) because the release unit splices nothing at loop, `while`, `switch`, static `eval`, `lmap`, `dict map`, `catch`, `try`, substitution and `uplevel` sites (ruled: dataflow area's); `an_inlined_body_inside_a_static_eval_keeps_its_value` and `an_inlined_body_in_an_lmap_body_…` still fail at their release-unit assertion (dataflow area's).

## Execution area, 17 November 2026

Crates: `tcl-codegen`, `tcl-vm`, `tcl-vm-cli`, `tcl-engine-api`, `tcl-engine-tclvm`, `tcl-engine-wasm`, `tcl-cmd-core`, `tcl-cshim`, `tcl-bytecode`, `tcl-runtime-api`, `tcl-spec-hooks`, and `runtime/rust`. Measured as the hand-over describes (one nextest selection, all features, `TCL_LSP_REQUIRE_TCLSH=1`, `TCL_LSP_JIMSH` set). Baseline on the split tree: `lists/execution-failing-2026-11-17.txt`, 310 of 5,482. Now 299 of 5,482 (last full run after the IDELETE commit, plus one test-only fix since), new 0 on every push.

Landed since the hand-over: the token-owned trace check in the common AOT plan (ruling; `tcl-compiler` lib fixed 2); `interp eval` transfers a dying child's result before the child is torn down (3); a compiled operation entered before its arguments is not replayed at its own resumption (2); the manifest fixture's service reaches the entry-aware compile paths and an escaped `set` head is compiled as tclsh 8.6+ compiles it (3); a deleted interpreter evaluates no further command, per release (new release table against tclsh 8.4.20 and 9.0.4); the `string` ensemble token pinned by behaviour (ruling; 1).

Open, by owner:

- **Pack reference bodies (`tcl-spectcl` `codegen_stamps::reference_bodies`, 3).** The live path splices nothing (see the ruling above). Measured since: a release unit's procedures cannot run as compiled in a VM either: `run_module` admits them as foreign, and even merged as the current service's artefacts they are adopted only with a native namespace context (`CachedProcedureArtifact::admitted_for`), which a release unit's `Authored("::")` procedures lack. Proposal with the coordinator: keep the compile halves, turn the VM halves into the live-path pin, and cover the VM's `ReferenceBody` admission with a hand-built claimed function in `tcl-vm`. Experiments kept outside the tree; nothing landed.
- **`command_mutation_deopt_e2e` (3).** `a_running_function_is_checked_against_its_manifest_when_the_pin_changes`: deferring a pin made from a native command removes the host error, but a function run holds an enclosing entered operation whose currency captures the pinned context, so the pin cannot install before the host call ends; needs a sanctioned re-issue of entered operations' context (asked). `active_proc_frame_revalidates_a_cfg_consumed_eval_head` waits on static `eval` lowered under the bytecode target (dataflow; tclsh 8.6 and 9.0 invoke `eval` there). `active_inlined_namespaced_boundary_replays_in_its_defining_namespace` is the ordinary inliner (next).
- **`tcl-vm` library (21).** Each its own cause. Jim `+ - * /` commands are missing from the registry and the VM (`cmd_try` Jim `dash-fallthrough`: jimsh 0.84 answers `wrong # args: should be "- number ?number ...?"`, the VM `invalid command name "-"`); registry first. `cmd_oo::native_context` `self n` under 8.6: the recipe accepts any prefix of `namespace`, as C 8.6's `TclCompileObjectSelfCmd` does (tclsh 8.6.18 to 9.1.0 answer the object namespace), but the 8.6 method body never reaches it; not located. `execution_name_policy` counted-NUL `array exists` as the hand-over describes. The rest unexamined.
- **`tcl-spec-hooks` `const_fold_e2e` `f5-iapps` row** waits on the optimiser folding inside a braced procedure body under `f5-iapps`/`f5-tmsh` (sent to dataflow-optimiser with the fixture).
- **Still as the hand-over lists:** the ordinary inliner in-crate, the WASM native tier (16), the remaining rows (bare CR in a braced script, registry compile gaps, Jim `binary`, four `tcl-cshim` rows, `set_release_pins_the_numeral_grammar` for 8.6, two `runtime`-engine spec-hooks rows, threads), `runtime/rust` (60, not started) and the duplicate-test collapse.

## LSP features area, 17 November 2026

`tcl-lsp-core` (whole library, semantic tokens included) and the navigation family of the server e2e suite. Baseline at `30783a0e`: [`lists/lsp-features-failing-2026-11-17.txt`](lists/lsp-features-failing-2026-11-17.txt), core 530 of 3,642 (14 tokens), e2e 278 of 1,651 (navigation family about 130). Latest: core 509 of 3,653 (at `73f3ea68` 510, then the superclass hover); e2e 265 at `b2a2e549` (17 fixed, 4 new: one class-facts regression, two known load flakes, one diagnostics test).

Fixed since the baseline (core new 0 each time; e2e new failures rerun three times alone):

- Declaration documents (ruling of 17 November): the readonly source structure walks a document grammar's member bodies at every depth (folding), hover documents a non-block member row (`arity` in `command {}`) from the document registry, `format_tcl` captures the original syntax layout so member blocks indent at every depth. e2e `spec_packs` folding, hover and did-you-mean pass.
- Workspace index: a cross-file `interp alias` or `rename` call settles in the link-following view through the workspace link map; a body-only edit no longer re-settles every document; a cross-file call to a procedure whose name is not text settles (links compared by source-name slot); inherited path constants reach any depth of a `source` chain (the fixpoint was capped at five hops).
- Navigation: server references on a release profile list namespace-variable and caller-frame reads through the navigation selector; go-to-definition on a `superclass`/`mixin` word whose class another document declares (`WorkspaceIndex::class_relation_targets_at`); hover on a relation word names the class its lookup selects.
- Completion (ruling): release-path instance candidates offer the family's exported built-in object methods from the registry, hidden where the nearest class unexports them.
- Tokens (ruling): the project-level token queries advise from the plain registry under a missing overlay.
- Rename refusal reasons: a namespace rename onto an existing namespace says so; a namespace-variable refusal names the computed-name site (`variable $n` in the same namespace, `namespace upvar $ns version local`) through `namespace_variable_rename_hazard`, read only after the strict route refuses.

Waiting on other areas (fixtures sent):

- Class facts: standalone `oo::define ::C {...}` reopening a class declared elsewhere (about 17 `workspace_index::tests::class_dispatch`; arriving as `external_class_contributions`, which `index_classes` will merge); regressions from `436e60a3` (`rename_class_refuses_dynamic_relation_reflected_and_colliding_uses`, a proof consumer, and `definition_my_dispatch_resolves_when_class_extended_via_separate_oo_define`); lenient-`tcl` display facts (namespace procedure over a pack command head in `tcl-lsp-db`, `set` in `namespace eval`, cross-file `my` target); uncalled method bodies for display (hover pattern/format, caller-frame reads in a constructor, member lenses).
- Analyser binding: Jim `alias` reference; dispatch-table literal invocation without name input or lookup; no reference after `package require opt` and `OptProc`; `source $dir/leaf.tcl` records no path plan when the document does not set `dir`; the computed-index array root and the `namespace upvar` declaration flag (forwarded by values); the `tcl-lsp-db` project selectors (`project_source_roles_select_current_call_declaration_and_formals`, `project_class_display_does_not_recover_refused_receipts_from_report_maps`); wildcard import (design item).
- Diagnostics: `param_traits` for `[set $v]` (waits on binding's formal value stage).
- `tk` ensemble `-map` splice after `package require Tk` (three copies of one fixture: core definition and hover, e2e definition); the fixtures also need `package require Tk`, since `::tk` does not exist in plain tclsh.

Traced, not changed here: rename's collision coverage needs a completed or conditional world for every document, and a conditional completion only comes from a `source` chain, so a consumer whose world stops at another document's procedure refuses ("a completed original command world is unavailable"); the same gap gives "References unavailable" on a lens whose subclass is in another file. Member lenses say "at least N" where the rename-grade census cannot classify a command (`Bar new`, `$b get`, `dict get`); member rename in bodies the analysis did not enter stays refused (owner question).

Asked of the coordinator: four lenient and release namespace-variable renames (`tn_…_dynamic_name_under_another_namespace`, `tp_…_alias_in_another_namespace`, `fn_guard_…_computed_alias_of_another_cell`) refuse because `original_variable_rename_is_complete` counts every dynamic name and alias obligation in the document, though the per-site hazard rules the site out; narrowing that gate is a strict-rename change in `tcl-compiler`.

Ruled 17 November: descriptors in bodies the analysis did not enter come from the compiler's entry-independent binding (see the rulings list); the consumers here follow once the query exists.

## Compiler dataflow and optimiser area, 17 November 2026

Baseline `lists/dataflow-optimiser-failing-2026-11-17.txt` (`tcl-compiler` and `tcl-registry` on `30783a0e`: 2,230 of 15,579 failing); last full run 2,138 of 15,595, new 0 from this area. The 23 `tcl-codegen` `it_3 optimiser_codegen_residual` tests are this area's (coordinator ruling).

Landed: a proved call of a document procedure or class no longer flags unretained executable roots (`9e642c85f`); a constant store whose only reads are in a deleted dead store is removed (`26f88a87f`); a store-shaped statement with no proved definition refreshes every live value, which removed the `for`/`while`/`try` miscompile where `puts $x` after a loop became `puts 1` (`e3289f4bd`); O107 reaches the output (`2743377c7`); a proved source literal folds into an expression operand on 8.5 to 9.1 (`e39ac630b`, transcript in `expr_operand_literal_reading`, F5 is BIG-IP check 17); the codegen residual fixtures run on tcl8.6 (23 to 15 failing).

Open, in order:

- Flow-sensitive untrust after an unknown head (coordinator ruling of 17 November): a statement finished before the unknown command keeps its constants; bounded vs unbounded `unknown` per #2427; fail closed where order is unproved. The top-level `error boom` case is `module_bindings` (analyser-binding).
- `optimiser_codegen_residual`: 9 class rows wait on the walk entering method bodies; 2 `prop_assign_expr` rows get the fold as O101 (question with the coordinator); the `try` row; the lindex opcode row is execution's.
- Diagnostics: `sccp.executable_blocks` holds a block whose only entry is a folded branch's not-taken edge under a native Direct entry (`existence_folds::info_exists_*`, 14 tests).
- Execution: no fold inside a procedure body under `f5-iapps`/`f5-tmsh`, and no O101 for `expr {1 + 2}` under any F5 dialect (`tcl-spec-hooks const_fold_e2e`).
- O122 tail recursion never fires (`tcl-lsp-db` `compiler_diagnostics::*`, 4 tests).
- An iRules handler constant (`set p /Common/api_pool; pool $p`) for `tcl-irules` `walker_matches_golden`.
- Inlined bodies in nested contexts (loop, while, switch, static eval, lmap, dict map, catch, try, substitution, uplevel) for `tcl-spectcl` `splice_matrix` and the two `codegen_stamps` tests.
- Hand-over items 5 (explorer prints `sccp.values`), 7 (three fused-expression rows), 8 (`ssa::tests` effect calls), 10 (table collapses).

Handed to others: walk retention of loop-body and multiply-walked operands, and `definition_operands` returning unknown places (analyser-binding); procedure transfer summaries and upvar-link SSA defs (the `dataflow` issue session); `object_handle_facts` determinism (analysis-performance); `unit_scope` cross-file slices (values).

## Compiler analyser and binding area, 17 November 2026

Session `analyser-binding` (hand-over `handover/analyser-binding.md`). Whole `tcl-compiler` suite, test profile `opt-level 1`, compared by test name against `lists/analyser-binding-failing-2026-11-17.txt` and then each previous run; other areas' commits arrive with every rebase, so "new" is checked against the parent before it is called mine.

| Point | Run | Failing |
| --- | --- | --- |
| Baseline at `30783a0e` | 13,130 | 2,229 |
| Grammar threading and startup variables (`a2946113`, `9d1fe0e7`) | 13,131 | 2,226 (fixed 3, new 0) |
| Stock object types (`ae7b3871`) | 13,133 | 2,194 (fixed 39, new 7, all handed over) |
| Path barriers, caller scan, advice frame, quoted expr operands, `entered_site` (`1b8133e8`..`9d663f53`) | 13,153 | 2,118 (each new 0) |

Landed: both `dialect-drift-ok: unreviewed` markers removed; startup variables seeded under the namespace-cell key; the stock-object-type ruling, the premise ended by any host entry including `host_extensible_command_table` (fixtures: `SourceAnalysisEntry::analyse_in_extensible_host_for_test`, `build_unit_in_extensible_host_for_test`); an unread command's path-constant barrier after its own words; the caller scan skips `<word-effects>` carriers (hand-over item 9); an unentered site takes its declaration advice's frame (lenient `tcl` body statements get their Logical purpose); a command in a quoted expression operand is a source command (hand-over item 7, first gap); `SourceCommandBindings::entered_site` for diagnostics.

Handed over and accepted (coordinator): W210 after a nested unknown head and a false W242 (diagnostics), the `try`-in-`for` handler fold (dataflow), `cu_top_level_eval_body_escapes_via_cu_map` (values), `phi_undef_memo` budgets (analysis performance). Routed: the `namespace eval [list ...]` reference, the dead-site resolver fallback (diagnostics, landed); lenient `tcl` `calls()` purpose (values); F5 handler and rule bodies (taint, by ruling).

Open, with what is known:
- Operands of a body walked more than once (two calls, loop iterations): the walk withdraws a site's retained operands when walks differ, and compiled operands carry the activation (`.../site:47` vs `.../site:51`); the body unit's SSA context is a joined `Unknown` frame. A per-argument operand join is held (scratch diff) until the `dataflow` issue session's `declared_frame_view` lands; then land it with `written_definition_places` returning unknown places for missing operands. Witnesses: it_3 `a_store_does_not_sink_past_a_condition_that_reads_it` (control row), values' for-body store, w241 `incr i $s`.
- Catch result variable has no SSA definition: the catch end has no source carrier (`CapturedCatchOutputs` evaluates no words), and its point context is widened because point contexts widen every call's after-state (the transfer re-resolves under a profile-only context and declines) and the exception edge joins those after-states. Needs a decision on what partial effects a raising statement contributes to its handler.
- `source $dir/leaf.tcl` with `dir` unbound records no path plan: written-word observations exist only at dispatched sites; asked lsp-features whether the plan is navigation-only before adding a lexical fallback.
- `puts [info exists x]` in a lenient `tcl` procedure has no declaration advice (statements with a command substitution get no declared layout there).
- `uplevel 1` body in an uncalled procedure is never entered (needs an unknown-namespace walk); a child interpreter has no command world of its own.
- Queue from peers: W123/W125 presence at unreached sites (`then` after a raising `if`), coroutine `yield`, `rename puts {}`, `namespace unknown {}`, auto_path providers; param-trait formal values after a raising consumer; `info exists` condition barrier under a captured native entry; computed-index array roots and `namespace upvar` otherVar as declarations; `lassign` in a nested body; `foreach x [list ...]` unstructured; package_requires gaps; pack Body-role scripts; db logical callback arity; lsp-db project selectors; wildcard import, dispatch-table literal, `OptProc`, Jim `alias`, Tk ensemble `-map` splice; `clock format` ensemble admission; `tcl::idna` registry words under 9.0.

## Class and object facts area, 18 November 2026

`tcl-compiler` class factories, class definition scripts, method bodies, named instances and class cards, lenient `tcl` display facts, and (per the scrub table) the lowering family. Baseline at `30783a0e`: [`lists/class-facts-failing-2026-11-17.txt`](lists/class-facts-failing-2026-11-17.txt), 2,229 of 13,130. A class-fact push is measured on `tcl-compiler` and on the `tcl-lsp-core` groups `rename`, `references`, `definition`, `workspace_index`, `call_hierarchy`, `semantic_tokens`, `document_symbols`, with the required oracles (`TCL_LSP_REQUIRE_ALL_TCL_ORACLES`, `TCL_LSP_REQUIRE_JIM_ORACLE`, `TCL_LSP_REQUIRE_TCLSH`) and baselines taken only at clean `origin/work` heads.

Landed:
- `ea179d00` (held batch 2), `436e60a3` and `1524a0e6`..`7bedbf45` (closed `oo::define` route; `AnalysisResult::external_class_contributions`).
- `9eccd049`: a TclOO creation makes its missing qualifier namespaces (`original_created_definition_key`; tclsh 8.6.18–9.1.0 make `::nope` for `oo::class create ::nope::Y`, while `proc ::nope::p` raises). A creation through a source-class constructor (`::X create ::a::b`, `Meta create ::T::D::class`) still declines; that belongs with the user-metaclass creation.
- `f6d942f3`: a mode option before `--` leaves a `switch` subject known (`tcl-registry` `subject_selection_is_unknown` dropped every family-tied option, so `switch -exact -- $x {…}` lowered to a generic call and withdrew the world for everything after it). Fixed 48, new 0. The codegen half (entry-less native switch emission) is execution's.

Test scrub: [`../test-scrub/class-facts.md`](../test-scrub/class-facts.md) and its ledger (status column in the shared vocabulary). Repairs pushed as their own commits; 8 repaired, 2 exposed.

Wrong answers and routings: (1) `proc` into a missing namespace: analyser-binding; (7) ruled (a statement after a proved error yields only editor-tier facts); (10) `aliases.tcl`: analysis-performance; (2)–(6), (8), (9) open. `project_class_collection_keeps_lookup_barriers_and_final_factory_occupants` is not a regression on `work` (it is in every baseline list; it passed only in a run that carried a parked local commit).

Queue, in order:
1. User-metaclass creation (`Meta create NAME BODY` where `Meta`'s constructor is inherited from stock `oo::class`): blocks 11 `deferred_creations` rows, 6 `load_time_paths` rows and the server/e2e metaclass chains. Shape agreed with analyser-binding: publish through `selected_class_publication`, `Meta` as `original_factory`, no kind parameter on `OriginalNamedManufacture::install`. The constructor route (`walk_document_target` → `walk_original_constructor`) is where the call arrives; `stock_inherited_class` leaves `lifecycle_entries_closed` false.
2. Lowering items: `switch -mode $x {…}` without `--` abstains on 8.5+ (tclsh reads `$x` as the subject there; 8.4 raises `bad option`); procedure-target folding (`lower_proc_body_module_for_bytecode`, execution); I231 escaped pattern values and the unpinned-release option subject (diagnostics); `catch` under lenient `tcl` lowering to "malformed catch" (values).
3. Workspace classes reaching the walk under `tcl`, routed into the Logical record (lsp-features waits; includes the navigation wrong answer `tn_an_inner_namespaced_class_shadows_the_global_one`).
4. `my <property>` is recorded as a property reference; tclsh 9.0.4/9.1.0 dispatch only `<ReadProp-name>`/`<WriteProp-name>` and `configure -name` (lsp-features).
5. The entry-independent binding's self-dispatch arm (after analyser-binding lands the query); uncalled receiver method bodies; lenient `tcl` display facts; frame contents across `Foo new` (values).

## Value transfers, escape, shimmer and types area, 17 November 2026

Session `values` (hand-over `handover/values.md`). Last whole `tcl-compiler` run (17 November, 16:00 UTC): 13,145 run, 2,124 failing, 296 in this area (325 at the baseline, `lists/values-failing-2026-11-17.txt`). New against each previous run: 0.

Fixed on 17 November: the owed unresolvable-head witness row; `scan` roles from the count resolver in the value view; `foreach` loop-variable element types; the native store route admits every written variable; a literal `incr` amount no longer makes an opaque catch a barrier; a transfer summary whose link fact is unstated no longer claims error-only completion (unsound); top-level re-runs; a nested write lands in an ordered evaluation on the native source (`expr {$x + [incr x] + $x}`); a definition-free statement is asked how it completes on the value route (`error boom`); the tcl-codegen residual place tests read the consumers' positioned route; two expectations by ruling; the shimmer tests for an Int read by `eq`/`lt` expect no S100 (ruling of 17 November; tclsh keeps the representation). Gap: no catalogued diagnostic reports two numbers compared as strings (`expr {$x lt $y}` with Int operands).

Open, by owner:

- This area: 108 witnesses, 35 `shimmer`, 27 `unit_scope`, 22 `global_write_info`, 21 `core_analyses`, 13 each `var_escape_cfg`, `native_integer_proof`, `dynamic_names`. Per-dialect expectations for the f5-irules handler rows (ruling of 17 November: handler stores stay Overdefined in `sccp.values`) once the taint session's frame-identity fix lands. The `handler_widening` fixtures to state bounded or unbounded unknown heads (ruling of 17 November) once the flow-sensitive untrust lands. The `tcl-lsp-db` cross-file slice question (`::other` recorded with an opaque caller).
- Analyser and binding: module-wide untrust after a top-level proved error (`module_bindings`); no invocation metadata inside a literal `uplevel 1` body; the source purpose is None for statements in a procedure body under the lenient `tcl` environment (barrier on every command there); a catch result variable gets no place (no binding site for the catch end; captured outputs resolve to an unknown place); two occurrence facts from lsp-features.
- Dataflow: a flow-sensitive untrust after an unknown head (ruling); a write that vanishes from SSA (`set x $i` in a `for` inside a `try`).
- Dataflow issue session (#2408): SSA symbols for a link local through `upvar 1 $name v` (procedure-summary witnesses).
- Class and object facts: frame contents across `Foo new` of a class with no constructor.
- Taint: f5-irules procedure called at a rule's top level names its variable by a frame identity.
- Analysis performance: the three tcl-codegen `rebase` tests (memoised receipts).

## Analyser diagnostics area, 17 November 2026

Session `session_017u5g3HXzMVEcpUS6bxGcmA` (successor). Area and queue: [handover/diagnostics.md](handover/diagnostics.md). Baseline on `30783a0e`: 13,130 run, 2,229 failing, 377 under this area's prefixes (`lists/diagnostics-failing-2026-11-17.txt`). Last full run (21:00, before the rebase onto `02bcb21f7`): 13,162 run, 2,104 failing; 449 in this area's scrub families (405 without `it_4 analyser::class_factories`).

Now: the scrub ledger (`docs/work/test-scrub/ledger/diagnostics.tsv`), before any further fix.

Landed: recovered tail checks a prefix-declared procedure's arity and the registry's selector errors (W001/W145/W002/W004); `7a1d1983` stays; regex patterns through a variable on a release profile; a named child interpreter created inside a substitution; interp create fixtures analysed as source; interp alias target asserted per layer; a registry command's lookup at a site with no execution proof (diagnostics only); `namespace eval ns [list …]` operands read in the calling frame; scan `%b` no-match from 8.6; W306 leaves variable-only patterns alone; a concatenated eval-family script is trimmed as `Tcl_Concat` does, its declarations keep their written layout and its static commands get the registry's count errors; fixtures that read unset variables or imported from a namespace never created now bind or create them.

Waiting on other areas (sent with fixtures and traces):

- `analyser-binding`: loop-body lookup state (`foreach … $items` body, `for` clauses); W210 after a computed-name callee; `report` package bodies and object; child-interpreter `proc` (a design item); formal values at a raising read (param traits, lsp-features' token test); W123 presence for coroutine, `rename puts {}`, `namespace unknown`, `auto_path`; presence at unreached sites (W123, W125; `entered_site` landed in `9d663f53`, to be used here); registry words for `tcl::idna` and under the lenient `tcl` profile (W120); the zero-trip `for` declaration flow; a created Jim class instance or bodiless `oo::class create` instance draws W307 (the `set s [X new]` is not lowered as an assignment), cc class-facts; `"prefix$pat"` reaches the option scan as plain Dynamic (`EffectiveInvocationWord` drops the literal-prefix fact), so W304 fires and W306 is withheld.
- `dataflow-optimiser`: `info exists` folds under a native Direct entry; a control statement's nested unseen-call marker has no clobber (`foreach y [operation x]`); `Incr` with a variable amount has no SSA definition (W242).
- `analysis-performance`: nesting-depth timing; `phi_undef_memo::nested_if_stages_*_linear_time`.
- `taint`: W201 emits nothing even with every read bound (`path_concat::tests` red too).

Open here, not yet traced: `unresolved_class_name` on `::a::::p` (naming owner question), `const_cmd_subst_set_rhs` head resolution on a release, `namespace eval` dead store (W220), `report_scoped_commands` fixtures, `uplevel 1 set x 5` writing the caller's frame (the concatenated window is walked under a derived origin).

## Tk and TclOO issues area, 17 November 2026

Session `session_017u5g3KsHnGzMmqgP3e6dJj` (successor). Area and queue: [handover/tk-oo.md](handover/tk-oo.md). Baseline before any change: `tcl-compiler --lib --tests` 2,229 of 13,129 failing, `tcl-lsp-core --lib` 530 of 3,642 (`lists/tk-oo-failing-2026-11-17.txt`).

Landed: #1956 (`9ad2184c`, unentered callback selectors as read-only references; lsp-core fixed 12, new 0). `catch_in_while_condition` (fixture defines `some_op`; with it undefined tclsh loops forever). #832 compiler half (`23842515`, `EntryProcedureFrame` on `ResolvedAnalysisInput`) and lsp-core half (`3ec899eb`, the `tclIndex` survey runs in the entry frame with `dir` the index directory; `pkgIndex.tcl` stays unframed). #2324: widget publication (`e5da3930`, `CREATES_WIDGET` on 37 Tk constructors), the `Instance` binding kind (`d8f6dd62`, `a7ada747`), fresh-string result selection (`8a762c80`), `destroy` withdraws widget bindings (`8426db99`). Clay inventory refuses a definer the document replaced with `proc` or `rename` (`7e1306a5`). Scrub ledger `test-scrub/ledger/tk-oo.tsv` (`9948462b`).

18 November: top-level replay starts from the entry's command-world availability (`29547433`, compiler fixed 2, new 0). Tk widget methods on the typed registered-instance route, display tier only and gated on the owning package being loaded: completion (`cdfb73bc`), hover (`6bf40584`, lsp-core fixed 3, new 0), semantic tokens (`017d6ccd`, the `widget_bareword`/`widget_var_captured` fixture rows; the fixture test stays red on lsp-features' rows). Shared selection in `tcl-lsp-core/src/registered_instance.rs`. Still mine: the compiler publishes a Tk instance without `package require Tk` (#2324 follow-up).

Open:

- #832: a write through a loader's pre-installed `global` link to a global that did not exist yet is not visible through `::` (with analyser-binding).
- #1655: bisected. `set test {...}; eval $test` leaves the command world unproved where `eval {...}` does not, so clay.tcl's feature probe (`foreach {flag test} {...} {... [eval $test]}`, lines 772-784) makes the later `if {[info command ...] eq {}}` guard around `MotherOfAllMetaClasses` undecidable. Not `package require md5`. Fix (walk `eval` of a proved constant as that literal) proposed to the coordinator; analyser-binding's area. Patch written and parked: it waits for analyser-binding's walk fix, where a call whose body writes a linked global must move that variable's contents epoch at the call site. Witness: it_4 `an_eval_of_a_script_the_lattice_cannot_prove_stays_a_blocker`, second prefix (tclsh 8.6.18/9.0.4/9.1.0: `procs=::M class=0`).
- From taint: review their `creates_instance_at` fix in `source_definitions.rs` when it lands; `.caption configure -text` under the `tk` environment clobbers `caption` (a call through a widget should take the selected method's declared effects).

## Cold workspace scan, 5 December 2026 (#2559)

Session `session_017u5g3L1HV4Wx2jNu4rGPqQ`. Cold scan of Tk 9.0.4 (252
files, `library/text.tcl` open), `ci` profile, one 4-core Linux host,
measured with `scripts/perf/scan_budget.py`:

| Build | CPU-s | Peak RSS | Wall |
| --- | --- | --- | --- |
| v2.2.6 | 45 | 0.49 GB | settles |
| `work` at `3eacfac8` | 453 when stopped | 9.0 GB cap reached | stopped at 560 s in the factory stage |
| this change | 295–318 | 3.33–3.84 GB | 102–112 s |

tcllib 2.0 (883 files, `modules/struct/graph.tcl` open) still does not
settle: v2.2.6 takes 360 CPU-s and 1.38 GB; this change passes 12 GB in the
merge stage after 417 s and 1,026 CPU-s, 577 files analysed by 9 GB.

Fixed:

- Rehome captured a complete analysis of every workspace file as a root of
  itself; only documents with a row that can source a child, and the
  children their edges reach, are captured now.
- Every per-file `CommandBindingRealm` stayed alive in the workspace index
  through `SourceOrderContext`, path-constant source expressions and the
  project source captures. They name the realm with `RealmIdentity` and no
  longer keep it alive; the factory and scan memos release their query memos.
- `world_preserving_procedure_stubs` built a compilation unit for every
  workspace file; it reads a structure-only walk.
- The subclass, declared-command and source-module views are published
  before the factory fixpoint, whose walks read them, so no walk is repeated
  after readiness.
- Per-file walks behind the factory fixpoint and the declared commands run
  across the blocking pool before the serial project folds.
- The declared-commands sync reads each view before publishing any and
  repeats until nothing moves (at most four rounds). Publishing as it went
  re-walked every provider serially and made the result depend on the
  visiting order.
- A scan batch no longer clones each analysis to extend the package resolver.
- Scan batches publish every 32 files: on Tk, batches of 8 and 16 cost 375
  and 313 CPU-s, 64 and 128 311 and 318 CPU-s, all with higher peaks.

Tk now spends 165 CPU-s analysing files, 84 CPU-s (23 s wall) on the
subclass, declared-command and source-module views, 43 CPU-s (12 s wall) on
the factory fixpoint and 3 CPU-s after readiness.

Still above v2.2.6, not fixed here:

- One file's calls to its own procedures, beyond what is fixed below. Each
  walk of a called body records an observation per call at its commands
  (normal results, compiler visits, declaration layouts), and every new
  observation is compared with all earlier ones at that site, so a call
  site walked many times stays quadratic there. `clock/rfc2822.tcl` walks
  its one `AddDatePat` call 192 times through five nested `foreach` loops
  over literal lists: 22.5 s with `tcl symbols`, against 0.34 s for
  v2.2.6. A body is also walked once per call path: `page/parse_peg.tcl`,
  136 PEG rule procedures that call one another, had not finished after
  4.6 CPU-minutes, and `fumagic/filetypes.tcl` (85,000 lines) passed 6 GB
  on its own, both with the shared buckets below but before the call
  widening. Four workers overlapping such files are what push tcllib past
  11 GB.
- Per-file analysis is about four times v2.2.6's (`tcl symbols` over the Tk
  files: 121 against 30 CPU-s). The CFG/SSA tail cannot be skipped for scan
  rows: `object_handle_facts` feed the index's method queries.
- The declared-commands fixpoint walks every file at least twice on a cold
  scan. Each document's view is every other document's declarations, so any
  change re-walks all of them. Narrowing the view to the commands a
  document calls, or settling world preservation over the call graph
  instead of re-walking, would make it one walk.
- At the end of the merge the index holds about 1.3 GB on Tk: call-site
  rows with their typed receipts (`original_lookup`, `original_name_input`,
  `resolved_command_reference`) 408 MB, `SourceOrderContext` 178 MB, and
  about 650 MB that clearing the index and the database does not release.
  glibc keeps a further 1.6 GB of freed memory (`malloc_trim` takes RSS from
  2.9 to 1.3 GB at that point); `MALLOC_ARENA_MAX=2` saves little and costs
  about 60% more merge CPU.

`make scan-budget` gates Tk (`scan-budget-tk`: 450 CPU-s, 5.5 GB, 360 s),
and the `scan-budget` job in `perf.yml` gates Tk on pull requests to
`rust`. `make scan-budget-tcllib` holds tcllib to 1.5 times v2.2.6 (540
CPU-s, 2.0 GB) and fails until the analyser item above is fixed.

Failing without this change too (at `de1d3e25`): eight
`it_4 source_structure_project_class_cards` receiver tests,
`source_rehoming_public` `multi_seeded_declaration_unions_every_runtime_identity_945`
and `sourced_file_defs_rehome_through_a_same_file_constant_variable_idx_46`,
and `command_refinement_workspace_public`
`autoload_commands_require_a_matching_index`. Clippy (`tcl-lowering`,
`tcl-codegen`), `check-host-lockfiles` and several drift gates
(`crate-layer`, `file-sizes`, `owner-resolution`, the cargo-metadata path
closures for `tcl-analysis`, `tcl-compile` and `tcl-native-plan`) fail on
files this change does not touch.

### Repeated calls to a file's own procedures

Analysing one file no longer grows quadratically in the calls it makes to
one of its own procedures:

- After 16 walks of one procedure body in an analysis
  (`MAX_PRECISE_CALL_WALKS`), a later call binds each single-word argument
  as an unknown word and enters one activation shared with the other later
  calls. Distinct calling contexts, and the variable cells their joins
  carry, stop growing with the number of calls.
- A `VariableCellTable` of 128 cells or more is split by key hash into 64
  shared buckets. A write copies one bucket, and joins and comparisons skip
  the buckets two tables share. The joins of constants, contents kinds,
  original name values, literal contents, generations, presence and origins
  visit only the cells the two states do not share.
- The join of every dispatch point at an offset is kept until the points
  change.
- A variable read keeps a lazily computed fingerprint for each calling
  context and finds a context by identity, then by fingerprint, instead of
  comparing it with every earlier context.

`tcl symbols`, `test` profile at `opt-level` 1:

| File | Before | After | v2.2.6 |
| --- | --- | --- | --- |
| `proc Module {m pkg doc exa} {global modules guide; lappend modules $m; set guide($m,pkg) $pkg; ...}`, 20 / 40 / 80 / 160 calls | 2.2 / 6.1 / 22.5 / 101 s | 1.1 / 1.6 / 3.1 / 6.1 s | |
| `support/installation/modules.tcl` | 78–87 s, 2.1 GB | 4.8 s, 0.37 GB | 0.35 s |
| `modules/htmlparse/htmlparse.tcl` | 27 s, 2.1 GB | 10.8 s, 1.06 GB | 0.42 s |
| `modules/snit/main1.tcl`, `main2.tcl` | 21 s each | 18.6, 18.2 s | 1.5 s (`main2`) |
| `modules/clock/rfc2822.tcl` | 29 s with the buckets alone | 22.5 s | 0.34 s |

`tcl-compiler-it` `call_scaling` counts variable-table work
(`tcl_names::variable::cell_table_work`) for 16, 32 and 48 calls and fails
when the second 16 calls cost more than 5/4 of the first. Cold scans with
the `ci` server: Tk 303 CPU-s, 3.50 GB, 103 s; tcllib still passes 11 GB in
the merge stage (340 s, 958 CPU-s).

`tcl-compiler-it`, `tcl-compiler` and `tcl-lowering` (`--lib --tests`):
the same 1,578 tests fail with and without this change.

## Analysis performance, 17 November 2026

Session `session_017u5g3LmJPuBQtB5DVx5VsA`. Baseline at `30783a0e`, one 4-core Linux host, test profile `opt-level 1`: `tcl-compiler` 13,130 run, 2,229 failing; `tcl-lsp-db` 248 run, 76 failing. Both lists are in `lists/analysis-performance-failing-2026-11-17.txt` (`<binary> <test path>`).

Structure-only analysis of the generated file (the probe in `handover/analysis-performance.md`), `tcl8.6`, best of three; realm and walk from `ANALYSER_PHASE` on one run:

| N | Lines | Total | Source walk (realm) | Analyser walk | Per walked command |
| --- | --- | --- | --- | --- | --- |
| 100 | 1,004 | 1.8 s | 0.9 s | 0.9 s | 3.0 ms |
| 200 | 2,004 | 3.3 s | 1.7 s | 1.8 s | 2.8 ms |
| 400 | 4,004 | 7.0 s | 3.9 s | 3.4 s | 2.9 ms |
| 600 | 6,004 | 11.4 s | 6.0 s | 5.4 s | 3.2 ms |

N=600 was 8.9 s on 15 November; the target is under 3 s. Full analysis: N=100 9.7 s, N=200 21.6 s (realm 1.8 s, walk 3.4 s, CFG/SSA diagnostic tail 16.5 s).

The [24 November name-world cost spike](handover/name-world-cost.md) uses the
same scaling corpus and the reconstructed 687-line Overrides input. On the
medium file ordinary analysis took 2.47 s, including 1.82 ms of direct
snapshot work. The completed result retained 33.91 MB with point worlds and
27.90 MB in the omission control. Both medium-file budgets were met.

Nesting, `proc deepnest {} {` around N levels of `if {1} {`, full analysis under `tcl8.6`, before and after `04e7f66f`, `bd9369cc`, `52a87747`: N=10 0.21 → 0.17 s, 20 0.46 → 0.33 s, 40 1.7 → 0.85 s, 60 4.2 → 1.85 s (from N=64 a depth cap stops the growth). What those removed: each command at depth k carries about k declaration-layout observations and sixty-odd consumers re-projected each (now memoised on the lookup point); every nested level copied all nested dispatch proofs, and every structured region a deep copy of its statement, so each clone or comparison of the unit was quadratic (both now shared). Still superlinear: the observations themselves (k per command) and the one deep statement copy per region at build.

`phi_undef_memo::nested_if_stages_*` (handed over by `analyser-binding`): the condition check's scope-alias ownership is now computed once per parent body and shared by its sites while no command-table, namespace or alias transition separates them (`analyser-binding`'s ruling; `ScopeAliasOwnershipShare` in `declaration_preview/nested_layouts.rs`, `ModuleCommandBindings::same_command_world_tables`; a root body's span starts at its first site in source order; `original_command_world` and `object_instances` compare by value when their allocations differ, because ordinary commands rewrite them without changing them). 60 stages: 23.4 s → 15.5 s at `opt-level 1`, ownership computed 4 times instead of 40 at 10 stages. Still over the 10 s budget (15.9 s at `a7ada747`+). Profile at 30 against 60 stages: what grows is `source_transition_advice` (`OriginalSourceTransitionSeed::prepare_for_query` → `BodyWalk::regions` → `retain_prepared_region_effects` → `retain_possible_effects`, 0.95 → 4.7 s), which, once a branch has written any advice cell, compares every cell of the original graph with the branch's, deep `NativeWord` equality included (0.8 → 4.0 s); `Lowerer::finish_module_with` → `retain_installed_procedure_body_units` (0.7 → 3.1 s) is second. Next: why a branch that writes no command detaches `cells`, and whether the per-cell diff can visit only the written keys.

`object_handle_facts` determinism: fixed in `eda2ad71` (a method's `DefinitionScript` owner without a retained coordinate made the module-relative report comparison refuse, falling back to raw process-unique ids; it now compares by ordinal within its own module).

Reported by the `server` issue session (#1657): every pack-set publish advanced `pack_hooks::evaluator_epoch()`, re-keying `CfgContext`, `FnLatticeKey`, taint and optimiser memos; fixed at the source in `tcl_spectcl::hooks::publish`. Still open here: under 200 epoch bumps over one unchanged file `FnLatticeKey` and `FunctionUnit` memos creep 6 → 75 even with interned GC capping `ValueTransferContext` at 16, so keys of old epochs are collected too slowly. Not investigated.

Per-body incremental analysis: with the `OriginalSourceOwnership` gates skipped, an isolated body defines no variables at all (`set x 1` in `proc a {} {…}` records nothing), because the isolated walk has no source realm to prove the head, and every naming receipt names the whole document image. Design (A) reviewed by `analyser-binding`: a body realm built from an image-free projection of the document realm at the body's entry (command and variable side) only schedules the isolated walk; every receipt-bearing output is cleared at graft and reissued by the same issuer the full walk runs, against the document realm, one issuer per commit with the `per_item == analyse` differential. Step 2 proved by experiment (`patches/handover-analysis-performance-body-wrapper-realm.patch`, an unverified probe with env switches, not for landing as is): building the isolated analyser's realm over the wrapper `proc NAME {PARAMS} {BODY}` and walking the body at its offset in that wrapper makes the fragment's `global_scope` and `all_variables` equal the full walk's for root-namespace procedures; a realm over the bare body text records no variable at all (wrong frame). What still differs is only the receipt-bearing output (`original_variable_symbols`, `original_variable_write_advice`, `original_variable_roots`, `original_conditional_registry_metadata`, invocation receipts), which is step 3. Step 3 under way in the same held patch: an isolated walk records `IssuerReplay` entries and the graft clears the fragment's receipts and replays each entry on the shell at the body's offsets, mapping the isolated proc scope path onto `DeferredBody::scope_path`. Replayed so far: `CommandPrologue` (the head's static source names, then `record_original_scoped_body_advice`), `VariableReceivers` (`record_original_variable_receivers`, nested issuers suppressed while it runs), `VariableReceiver`, `QualifiedVarRef` (the fragment's `qualified_var_refs` are then not merged), each with the walk's `body_depth`; the shell now also runs `record_original_formal_variables` as `analyse` does. Result with the gates skipped (`zz_probe_owner_diff`, `PROBE_SKIP_OWNER=1 PROBE_WRAP=1`): per-item equals `analyse` for procedures in the root namespace and in named namespaces (wrapped as `proc ::NS::NAME {…} {…}`, which runs the body in the same namespace and keeps the wrapper prefix no longer than the document's; a longer prefix falls back), with and without formals and nested control flow. With the gate narrowed instead of skipped (`PROBE_WRAP=1` alone), plain procedure bodies take the incremental path and equal the full walk. Since then: replayed variable occurrences and roots are placed where the full walk issues them (after the shell's entries that start before the body), duplicate procedures fall back (the full walk now lets a redefinition replace the earlier locals), and a replayed body falls back when it creates objects or declares procedures or classes. Over the `per_item` group that leaves 9 tests turned green and 5 differing: `instance_creation_in_proc_body` (`Dog create rex` in a body: the body's wrapper realm does not know the document's class `Dog`, so the walk records no creation), `counted_class_metadata_requires_original_owner_in_per_item_body` (the isolated analyser records no class for `oo::class create C\uD800 {}` although its wrapper is the whole document, so it skips some of `analyse`'s pre-walk setup: compare with `full_analysis.rs` from `realm-start` to `walk-start`), `instance_creation_before_class_definition_stays_unresolved`, and the two security parity tests (`source_paths`, `source_patterns`: `proc f {} {set p lib.tcl; source $p}` under `tcl`). The first needs design step 1, the entry projection of the document's command world into the wrapper (classes, procedures, aliases visible to the body); the second a shared pre-walk setup for the isolated analyser. Methods need a class-body wrapper. An OO fixture's two plain `analyse` runs already differ (`object_handle_facts` carries a process-global `ProcedureModuleId`; sent to `dataflow-optimiser`). Then: remove the env switches, the gates, and run the `tcl-lsp-db` memo tests. Cost note: the replay reruns every body's issuers against the document realm on each edit, so the per-edit saving is the rest of the body walk, not all of it.

## Taint and iRules checks area, 17 November 2026

Session `session_017u5g3HGxE6CxLNW1DgfVr9` (slug `taint`); hand-over in `handover/taint.md`. Baseline on the restructured tree (`30783a0e`, `cargo nextest` over `tcl-compiler` and `tcl-irules`, test profile `opt-level 1`): 13,234 run, 2,232 failing, 206 in this area (`lists/taint-failing-2026-11-17.txt`). Last full run (13,255 run, 2,114 failing): about 170 in the area; `taint::tests` 32.

Landed today, each measured new 0 on the whole suite: the `uri_split` test helper; a handler's sink wrappers, conditional transforms and T102/T103 positions read its hosted row (taint diagnostics only); `taint-barriers` re-applied (concatenating `eval`, ten fixtures on named releases); a braced `${name}` in a handler resolves its cell; a `RULE_INIT` store defines its global cell; a handler's `if` body keeps the advisory walk's world; a handler store is a semantic fact (`semantic_values()`), never an `sccp.values` constant or a rewrite; `regex::quote` and unset-`$cond` fixtures corrected; IRULE1005/1006 carry `ContextActionTier::SingleNotPreferred`; the naming owner reads a brace group without backslash-newline as its bytes (BIG-IP check 070); `HTTP::redirect [HTTP::uri]` silent by design (check 16 asks about `//host`).

Owned by ruling: every f5-irules handler and rule-procedure body fact, analyser-binding reviewing `command_binding` edits.

Queue: a rule procedure called at the top level names its SSA variable by a frame identity (values fixture 1); handler variables have no hover or document symbol (server-e2e-db); a handler substitution has no registry words (`registry_words_for_original_substitution`, 11 `f5-xc` tests); a top-level `when` binds to no target (`rule_declaration` 4, `bigip-report-gen` 5); the special-variable seed on `9d1fe0e7`; hand-over items 4 to 10; callback-replay `taint::tests` (audit session offers the `d9f49ecc` half).

## iRules, registry, SpecTcl and tooling area, 17 November 2026

Baseline on `30783a0e` (`lists/irules-registry-tooling-failing-2026-11-17.txt`): 100 failing in the tooling crates and 4 in `tcl-compiler` `rule_declaration`; server groups 32 of 131 failing. Since then, pushed to `work`:

- Row-level pack notices: `SpecPackNoticeKind::Row` (no fix offered), issued by the loader (`SpecPackNoticeSubject::for_rows`, one traversal per pack) and carried by `HookDecl.row`, `DormantHook.row`, `PackCommand.row` into `PackNotice` (dormant hook, refused stamp, refused declaration, pack-text backing); the server positions from the subject only. Fixes server `spec_packs::hook_bodies::granting_trust_reloads_and_installs_the_bodies`. A subject prints as kind, word and line; the golden `hooks` digest renders its own five fields, so no pack snapshot moved.
- Wasm builds: `tcl-spec-studio-wasm`, `tcl-lsp-server-wasi`, `bigip-query-wasm`, `bigip-report-gen/wasm` build and pass clippy (`generate_report` takes one `options_json`).
- Registry: `string is` option scan starts after the class (`-failindex` writes its variable); Jim `+ - * /` specs from jim.c (`commands/tcl/jim_arithmetic.rs`); `tcl-registry` 0 failing.
- Fixtures repaired: `tcl-sslictcl` X.509 projection generates its certificate with OpenSSL (the committed PEM is a redaction placeholder), the spec-studio coverage and case-list tests read the registry's split spec modules, the `eval`/`uplevel` body sweep skips concatenated shapes (tclsh 8.4, 8.6, 9.0), a taint test loads the iRules specs, the diagram card names a procedure by its written word.

Open, with the owner that has the fact:

- `tcl-spec-studio` `pack_formatting_uses_the_shared_spectcl_profile`: formatter reads `SourceSyntaxStructure::definition_member_at`; sent to LSP features.
- `tcl-irules` `inventory_uses_complete_live_expression_spans…`: the walk never records a command inside a double-quoted string in a braced expression (tclsh runs it); sent to analyser-binding. `walker_matches_golden` case 1 needs `set p …; pool $p` constant propagation in a handler; sent to dataflow.
- `tcl-diagram` 13, `tcl-explorer` 13, `tcl-cli` 40, `tcl-mcp` 3, `tcl-spectcl` 23: dependent on compiler facts (W210/W242 reporting, SCCP and optimiser folds, return completion codes, loop exit reasons, host procedure body cards, Jim diagnostics). Not yet sent individually: each needs a minimal fixture checked against tclsh.
- `tcl-bigip` `tls.rs` `factory_profile_materialises_available_default_certificate` includes the same redacted PEM; its owner should generate the certificate.
- Server groups (131 tests): 26 failing on 17 November evening, from 33; the IRULE1005/1006 bootstrap tests and the three `spec_packs` document tests pass. The rest are iRules taint publications and quick fixes (taint), `jim::*` and `spec_packs::a_closed_file_under_a_pack_extension_is_indexed` (not yet read).
- F5 crates: `tcl-irule-test` and `f5-cli` (29) wait on the execution session (`lassign` grammar not selected for the iRules profile in `LiveSession`); `f5-xc` (11) and the `rule_declaration` and `bigip-report-gen` event tests wait on the analyser session (`registry_words_for_original_substitution` answers `None` for an unbraced `switch` subject in a handler; a top-level `when` binds to no target and the realm answers `Rebound`).

## LSP server end-to-end and database area

Updated 17 November 2026 (session `server-e2e-db`). Baseline on the split tree: `tcl-lsp-server --test e2e` 1,371 pass, 280 fail of 1,656 (5 ignored); `tcl-lsp-db` 75 fail (library 60, six integration targets 15). Lists: `lists/server-e2e-db-failing-2026-11-17.txt`. After this session's pushes the full e2e run was 1,377 pass, 274 fail, new 0; `nextest` could not be installed, runs use `cargo test`.

Landed this session (each with its own commit and measurement):

- A position past the end of a line is clamped to the line's length for hover, completion and the code-action range; the five fixtures that had been moved inside the line are back at their original columns.
- Completion offers a global as `$::name` from a namespace frame under every release (`accessible_name`, `completion/original_variables.rs`).
- An alias hover leads with `**Variable**`; the held patch is removed.
- Hover answers a call head nothing resolves from the document's retained original procedure declarations (smallest qualified name, labelled `Possible procedure`, yields to a registry builtin); a declined source-view route no longer ends the hover request.
- IRULE1005/1006 collect bootstrap is offered as one not-preferred action from conditional advice (`ContextActionTier::SingleNotPreferred`); never in fix-all.
- A proc in a hosted outline is one symbol, not a vendor card plus a row.
- Overlay abstention (coordinator ruling): an overlay whose packs are not installed is a typed miss; the analysis abstains (no findings, no W123 for a pack command) and the server publishes one `ANALYSIS_CONTEXT_UNAVAILABLE` error at 0:0 (pinned by `report_publication_retains_unavailable_generation_status`); the miss is recorded when the analysis input fails; tokens read the plain registry for a miss.
- Server library unit tests (`cargo test -p tcl-lsp-server --lib`): 109 fail of 1,003 (128 at first measurement). 19 were fixtures that did not model a finished workspace scan (`current_diagnostics` is `Pending` until `workspace_scan_ready` is complete; `test_backend()` runs no scan, and a blanket mark breaks three tests that exercise the unready scan), fixed per fixture.
- Fixtures corrected with tclsh evidence in the test: `idx102` declares `::tk` first (`proc ::tk::X` in a nonexistent namespace is `unknown namespace`); the sourced-sibling hover allows the conditional-source marker (`source lib.tcl` is working-directory relative); the call-site slice fixture links its files with `source`.

Open, by cause. "Sent" means the owner has the smallest fixture.

| Tests | Cause | Owner |
| --- | --- | --- |
| `tcl-lsp-server` lib: `method_families` (about 25), `rename` (7), `navigation` (9), code lens (5), `readonly_reference_reports` (15) | Cross-file navigation answers `[]` or refuses (`a completed original command world is unavailable`). | LSP features, sent |
| `tcl-lsp-server` lib: `rewrite_wire` (4) | `optimise_unit` over a standalone unit yields no O127 where the database path yields two. | Dataflow and optimiser, sent |
| `tcl-lsp-server` lib: `command_refinement` cross-file (3), `workspace::library_indexing`, `project_inputs`, `source_rehoming` (about 20) | Cross-file resolution without a `source` link even with `crossFileResolution` on. | Coordinator ruling asked (toggle as opt-in, or a proved link) |
| `hover::hover_on_a_parameter_named_after_a_builtin_is_a_variable_923_idx102` (read half) | `$file` inside `namespace eval :: [list puts $file]` records no reference. | Diagnostics (`namespace eval` handler), sent via analyser-binding |
| `hover::a_wildcard_imported_textutil_submodule_command_hovers_qualified_923_idx3_idx4` | A bare head imported from a tcllib namespace has no registry binding; `tcltest` does. | Analyser binding, sent |
| `tcl-lsp-db` `class_factory_fixpoint` (7) | The chain beyond the first metaclass is not a class factory, even in one file. | Class facts, sent |
| `tcl-lsp-db` cross-file call sites (4) | Lib's slice keeps main's own `other` as an extra row; the expected branch fold is empty. | Values (`unit_scope.rs`), sent |
| `tcl-lsp-db` memo and re-run counts (about 20) | Per-body incremental analysis falls back to a whole-file analysis. | Analysis performance (ruling 1); tests unchanged |
| `tcl-lsp-db` `value_transfer_parity` (11), `project_token_inputs` (9), compiler-check memo parity (8), singles (8), incremental versus full (6) | Not yet diagnosed past the first assertion. | This area, then owners |
| `document_symbols::variables_set_in_a_handler_nest_under_it`, `diagnostics` iRules and `when` bodies | Variables in a `when` body are unknown to the analysis (hover is empty too). | Analyser binding, not yet sent |
| `diagnostics`, `diagnostic_matrix`, `precision_review`, `recovery`, `code_actions`, `vscode_parity`, `tcl91` compiler facts | W210, E005, trace arity, W128/W123 after `rename`, I230, S100 to S102, W103, O102, gating, bodies not entered, nesting-depth time. | Diagnostics, values, dataflow, taint, analyser binding; fixtures sent on 16 November |
| Fixtures to correct once their compiler fact lands | `switch_flat_unpaired_pattern_is_checked` (`set s a`), `itcl_method_bodies_are_analysed_end_to_end` (`package require Itcl`), `defstyle_body_typo_still_w123` (`package require report`). | This area |

## Scope and publication

Work is paused at the user's request after finishing the current autoload repair. All parallel investigations are stopped. Source/status checkpoints have been published to work and the periodic publisher is stopped. The final one-shot sync publishes this paused snapshot. The release verdict remains unchanged.

The release scope is the LSP and the naming, Compiler, Registry, Engine/VM and SpecTcl paths it actually uses. Separate VM, BIG-IP and ancillary feature work is deferred. Source advice must not acquire ordinary lookup, Native execution, completed-world, reference-census or physical-edit authority. Preserve source/input/owner/ancestor, ambiguity and currentness checks.

Main is the shallow `/workspace/tcl-lsp-partial` checkout, branch `work`, configured origin `https://github.com/bitwisecook/tcl-lsp.git`. Root owns Main, normal Scratch `/tmp/optimiser-settings-work`, the shared target and builds. Reviewed development pushes may precede green tests. The five-minute publisher is stopped at the user's request. Last observed completed sync before this snapshot: 2026-11-04T22:58:50.946757+00:00, head `30ff5b868ed8082c10438d77b3c0d4d130050ab2`. `/workspace/tmp/lsp-publication/{last-success.json,checkpoint.log}` records the final one-shot sync; tracked `repository-sync.json` records its checked source and manual snapshot hash. Credentials work. No PR, merge to `rust`, tag or release exists.

## Latest actual results

Receipt paths in this section are relative to `/workspace/tmp/lsp-merged-cohort/` unless absolute. Diagnostic overlays and later Main changes limit acceptance; a passing observation process alone is not a semantic positive.

| Scope | Result and remaining limits | Receipt |
| --- | --- | --- |
| Compiler47 v3 | Fresh build6m03; **44/46 semantic controls plus observation pass**. Seven interruption/cache controls, exact allocation join, escaped-name coverage and deferred-global callback controls pass. Only two expectations incorrectly require written `::format` instead of the Registry spec name `format`; both narrow corrections await rerun. Captured pins pass and overlay restores; later Main drift prevents current-Main acceptance. | `compiler-channel-namespace-47-diagnostic-v3/result.json.gz` |
| Core27 | Fresh build4m30; **25/27 pass**. Autoload headers, provider/effect refusals, regex, basic variable definition and directory controls pass. Two obsolete no-Logical-source-point premises are corrected, awaiting rerun. Same-ELF additional12 controls pass7/12: original O127 groups absent, constant-if selector wrong (actualO112), missing deferred-global reference and opaque-name coverage. The latter three corrections need their Core endpoint rerun; Compiler coverage/callback controls already pass. | `core-current-normal-27/result.json.gz`; `core27-additional-diagnostic-v1/result.json` |
| Server18 | Fresh build5m36; **36/37 mandatory and10/16 probe processes pass**. All original31, including four autoload/provider controls, and all four cooperation controls pass. Pattern negative fails its authentic indexed-occupancy premise before refusal. Failing probes cover variable end-cursor twice, standalone-only workspace-symbol premise, bare first autoload, and counted opaque methods twice. All3 overlays restore and captured pins pass; later Main drift prevents current-Main acceptance. | `server-current-minimal-v18/result.json.gz` |
| Native WASI27 | Fresh retry build4m29 succeeds. The parent refuses before tests because its parser treats four manifest-relative `src/*.rs` dep-info names as repository-relative. All four resolve to source paths already captured with matching hashes. A separate run of that exact fresh executable passes **27/27**, retaining all22 framing/poll controls and5 new Driver/framing controls. Parent refusal remains recorded; this is native execution, not Wasmtime or final-Main acceptance. | `wasi-native-units-current-v5-after-package-clean/result.json.gz`; `wasi-native27-relative-depinfo-diagnostic/result.json` |
| Linked containment | RMW19 **31/32**: Engine7/7, hooks14/14, VM10/11. Jim dictionary mutation precedes foreign-alias refusal. Early owner guard and genuine local-path control are adopted; VM11 rerun remains open. | `linked-rmw-current-v19/result.json` |
| Registry9 | Build4m42 succeeds, parent refuses before tests on20 previously unsealed VM fixtures. Separate exact-ELF diagnostic passes **9/9** with post-build pins unchanged. Parent prebuild/current-Main acceptance stays false. | `registry-channel-namespace-current-v1/result.json.gz`; `registry-nine-postbuild-diagnostic-v1/result.json.gz` |

Native27's first attempt failed at linking after disk exhaustion and ran zero tests. The failed package was cleaned before the successful rebuild. `/tmp/native27-failed-package-clean-2137.log`; `wasi-native-units-current-v4/result.json.gz`. Results after that exhausted-space attempt do not inherit acceptance from it.

SpecTcl/Registry19 completes in a separate five-ELF diagnostic: **17/19 pass**. All six publication controls and the retained native integration pass; two of three inline-service controls pass. Failures are CR pack-value normalization and LiteralArgumentValidator in the all-family VM control. Its parent refuses before tests on20 late VM fixture inputs; that refusal remains. `hook-publication19-postbuild-diagnostic/result.json`. Core45 builds dependencies but fails before all tests on ENOSPC while creating the test compiler temporary directory: **zero controls run**. `core-current-simple-45/result.json.gz`. No rerun is started under the user's stopping instruction.

## Hosts

CI [41913996564](https://github.com/bitwisecook/tcl-lsp/actions/runs/41913996564), exact `e5b98d38b99268660866a16e721bda379bac86a0`: **Browser succeeds**, all44 protocol checks and11 staged VS Code web smoke checks pass. Autoload resolves its tclIndex provider, the actual non-tabulated SpecTcl hook runs, and warm changed-content input moves its W142 marker correctly. Full log `/tmp/ci-browser-e5b98d38-job126868751609.log`, SHA256 `4542e5dc26bf07d2045ae3f91a480dedf5fdc6d218659f892137d91152514498`. WASI also succeeds:27 Rust tests execute under Wasmtime and35/35 host checks pass, including all12 busy exit-plus-stdin-close runs and both real hook checks. `/tmp/ci-wasi-e5b98d38-job126868751592.log`, SHA256 `4c172e6f335964760b1853f80e5a63636c82a81fa079ddc3f33b4a4378efdeed`. Native remains active at the latest read; no aggregate Native result is claimed. These host results predate the recapture patch.

A new explicit host run [41919112254](https://github.com/bitwisecook/tcl-lsp/actions/runs/41919112254), exact `02a9c35c696354020b233385749ded603f2858b7`, has successful Browser and WASI jobs at the latest read; Native remains active. This covers newer publication/cursor/head-eligibility source, but predates the final autoload recapture work. Ordinary CI and release gates remain required independently of this informational workflow.

Prior bc3ee run41905564051 fails: Native test futures imports and WASI obsolete async-trait macro fail compilation (both corrected); Browser initializes then panics on SpecTcl OS-thread spawn. Adopted wasm32 TLS service addresses that concrete panic and now passes the Browser host above. The prior WASI release module initialized but lacked subsequent replies; missing early stderr prevented assigning its runtime cause. The capture helper now preserves bounded stderr/lifecycle evidence even after an early harness failure.

Historical de5f run41888267930 Browser40/41 and WASI32/33 are superseded source-bound failures, not current passes. Its WASI busy4,000-call exit/EOF control times out12/12 twice at unchanged30s. All captured traces end in inline `driver.analyse` begin. The Native partial capture records2,680 selected cases,2,462 selected terminals and218 missing terminals; total1,904 pass/558 fail/4 ignored includes4 ignored outside selection. No aggregate success exists. `/tmp/ci-de5f-native-partial-receipt/receipt.json` retains all558 failure identities. Earlier cancelled/partial runs remain unknown where no terminal was captured.

## Open fixes and authority limits

- Variable cursor: public geometry proves a genuine complete variable word while the command-name prefix helper returnsNone. Second repair `0dcc9b57232` uses complete-command geometry. A fresh normal-library public probe now returns definition and hover at both inside-name6 and immediately-after-name7 for default and supplied Native inputs. Actual public Backend first-definition and variable hover also pass at both6/7 on the captured normal Native27 build. `/tmp/public-lsp-current-probe/run-receipt.json`; `/workspace/tmp/native-current-public-query-checks-2135/receipt.json`. Full Core cursor refusals still need execution.
- Autoload: the completed atomic repair passes **9/9 targeted controls** and actual public MemoryStore first, second and third definition requests. Both variable cursor6/7 public first-definition/hover checks also pass on the final normal library. The real paused-provider/input-publication regression, changed-provider/caller/input refusals, original five autoload controls and selected-scope/partial-group checks pass. The cause of repeated null results was the source-view aggregate gate, not missing provider bytes: a complete selected physical definition scope was blocked by an unrelated incomplete root. Definitions now use every actual required scope's complete/unconditioned/current projection; interpreted sources, partial groups, references, conditional advice and final leases retain their guards. Bounded full-query recapture handles real owner/input/provider republication. Receipt: final validation. Earlier7/8 attempts and their public failures remain preserved; temporary traces were restored and are absent from production. This does not certify all LSP requests or final release gates.
- Workspace symbols: probe39 incorrectly requires an inherited declaration to belong to standalone child analysis. Production already has a guarded source-view fallback. A probe-only correction must reach that route and the real endpoint before claiming success or failure; no production guard is relaxed.
- Pattern refusal: use actual Backend provider analysis/index rows under the retained path and policy. Class/procedure public producers exist, but the failing Backend publication premise is not explained; ordinary Object publication is not proved by the examined Native fixture. Retain authentic refusal assertions.
- Counted opaque methods: the provider retains byte-exact initial class/method syntax, not an ordinary ClassDef or complete current member table. Partial private integration is unadopted. A typed finite-workspace member-effects coverage owner must refuse unknown/alias/dynamic mutations and retain final source/input/census leases. Empty configuration rows are not absence evidence.
- O127: original positives remain unresolved and retained. No synthetic group, fabricated Native/Normal card, missing source owner or cleared dynamic barrier is accepted. Generic atomic-group/currentness tests now use a genuinely issued O125 pair; public policy execution applies both when unmarked and neither when one member is suppressed. New Core units await execution.
- SpecTcl `df2457f44a4`: exact plan tokens retire old tables, stage visibility until commit, reject late inserts and honor actor quarantine on tables/worker caches. All six publication controls and native integration pass in the19-control diagnostic. Two inline-service controls pass; all-family control fails due a real mixed-family emitter collision: later Constraints registrations overwrite LiteralArgumentValidator verbs. No fix is adopted. CR source hashing differs correctly, but a pack display value normalizes CR to LF on an as-yet-unisolated evaluation branch. Typed cooperative analysis passes7 Compiler,4 Backend and5 native Driver/framing controls; actual WASI lifecycle acceptance remains open. Atomic parsing/lowering/SSA and other inline jobs remain outside that cooperative guarantee.

## Gates and performance

Frontend checks pass after fixing local writable cache paths and npm executable modes: VS Code lint/typecheck and both bundles, shared report/Spec Studio checks/assets and installer tests. These are partial prep-pr checks with available Node24, not the prescribed Node26 final gate. Generated settings stopped when Cargo was absent from PATH; it must run with the configured Rust environment. Logs: `/tmp/lsp-prep-pr-checks-current-2124-bin.log`, `/tmp/lsp-frontend-checks-rest-current-2124.log`.

Latest completed Tcl evidence-format gate passes1,647 documents/23 checker tests (`/tmp/lsp-check-tcl-evidence-current-2020.log`); it does not certify execution provenance. Latest workspace formatting check passes at `/tmp/lsp-fmt-current-2200.log`, before subsequent recapture edits; edited Server source was formatted. The final edited Server/source-view rustfmt check passes (`/tmp/lsp-final-autoload-rustfmt.log`). Final workspace lint remains unrun; the current build emits two Compiler dead-code warnings. Earlier Clippy V22 eight-package pass is historical. Fresh strict lint/drift, `make rust-check`, `make prep-pr`, complete native/browser/WASI/editor and produced-package gates remain open. Four no-build packaging contracts are not current binary/VSIX/archive acceptance. The [release plan](lsp-release-pr-plan.md) retains sectionF, baseline zero-pass-to-fail, candidate extraction, documentation cleanup and final-SHA obligations.

**Performance remains release-blocking.** Historical30-line analysis3.88G instructions/20 edits620MiB improved to3.29G/410MiB and16.3s; later library work reduced recorded corpus236→160→85s on its captured inputs. These are not final release measurements. Original30-line input is not recovered. Retained-image query reuse `e7017f4e302` now has a bounded matched public30-site comparison:3,000 resolved calls, identical counts/stale refusal, alternating baseline83/87/88ms versus candidate39/37/37ms. It is a narrow debug-library query result across the captured builds, not corpus/interactive/cancellation/memory or release-build acceptance. `/workspace/tmp/native-current-public-query-checks-2135/receipt.json`.

**Edit latency (semantic tokens first, diagnostics in the background).** Server tracing showed edits waiting on stale Salsa readers, `-32801` retry storms while a dialect hint was pending, an uncached coarse tier, and a full-analysis-tier token walk. Now: a live publication cancels every tracked database clone; `cancellable_catch` also unwinds a superseded read *inside* long queries through the compiler's cooperative checkpoints (`analysis_control::unwind_point` never marks a job interrupted, so no partial tape can publish); the token request resolves a pending dialect hint itself; structure-only coarse seeds are cached per revision; non-lexical token walks skip regex-source and object-class maps. In the compiler, the next-line `noqa` walk is skipped when the source never spells `noqa`, and declaration-layout frame ownership compares a memoised projection instead of building a full `ResolveContext` per row (40k per `auto.tcl` analysis). Structure-only `auto.tcl` falls from 1.2 s to 0.68 s; edit→tokens on a settled document from 2.5–3.4 s (earlier 6–12 s with up to 32 retries) to 1.1–1.5 s with one try (contended timing, not a release measurement). Second round: a parentless `source_registry_words` memo on `AnalysisResult` (1.9k calls cover 230 commands per `auto.tcl` walk; rows are reused only while realm, input, configuration, the command's own head metadata and covering scoped bodies are unchanged; vendor-name documents skip it; emptied on completion) cuts ~20% of wall time in an A/B; the complete-prefix tape reuses the complete-program tape whenever one exists (identical computation without a fatal tail or region), and the constant-folding command-trust lowering skips trace/deferred-write observer scans no command-binding analysis reads. Structure-only `auto.tcl` falls from 3.90 G to 3.17 G instructions (~0.65 s). Settled edit→tokens on the release server: 1.4–1.7 s → 0.9–1.1 s (same machine, same runs; the first edit after open stays 1.2–1.9 s while the open's diagnostics are still running). An open seed or pre-index edit seed that a newer edit supersedes is now dropped instead of finished or retried, and edit seeds settle 100 ms so a keystroke burst runs one. Open: remaining whole-file preparations (complete-program tape and the lowering's installed-procedure query, ~0.7 G), path-constant collection over top-level definitions (~0.4 G), per-item `EnclosingContext` fallback on dynamic `source`, and the startup pack publication that discards the first coarse analysis.

## VM/runtime naming performance

shared-naming ports finished for the remaining hand-built `::` geometry in `runtime/rust` and `tcl-vm` (hidden-command and namespace report keys, qualified checks, compiled-local and `env` tails) through `tcl_syntax::naming::{root_unrooted_key_bytes, rooted_member_key_bytes, native_namespace_key_bytes, is_qualified, written_command_tail}`. Hot-path fixes: operation currency retains the pinned context as an `Arc` and compares profile identity instead of rebuilding `InvocationDialect`; the runtime caches its invocation dialect and `of_static_profile` memoises interned profiles; `DialectProfileKey` and `NativeCompilerPolicy` compare interned axes by pointer first; VM variable traces skip firing when `variable_observers_active()` is false; registry native-registration lookups use a one-pass per-dialect slot index and dialect semantics are memoised under the existing mutation invalidation; compiler advice-slot indexes are shared across baselines of one snapshot and registry metadata-slot projection is memoised. Measured (release, no LTO): runtime 1.9–2.1× faster on seven naming-heavy scripts; VM 1.8–2.3× faster on six, and proc define/rename/delete compile cost 128M→62M instructions. Validation: VM lib 1190/273, runtime lib 2297/107, six runtime integration suites and tcl-compiler `command_binding` 1017/318 are failure-for-failure identical to the unchanged baseline (release profile); tcl-registry lib 11 pre-existing failures identical; owner-resolution output identical (pre-existing LSP rows); clippy clean on every changed file, with 13 pre-existing tcl-compiler errors elsewhere; three pre-existing tcl-vm test compile errors fixed. Remaining: per-check currency call volume (~460/iteration), O(commands) compile scans (`native_compilation_commands`, binding-table slot scan) and `tcl-compiler` clippy debt are open. Validated on the pre-rewrite base `acaa85890`; after replay onto the rewritten `work` the upstream registration-slot index replaces this change's equivalent, and on the replayed tree the VM lib (1194/271) and runtime lib (2298/107) suites are failure-for-failure identical to that new base.

## VM/runtime interpreter overhead

Second pass (6 November) on the per-operation cost behind the ~100× gap to `tclsh 9.0`. VM: interpreter-level memos for the compiler policy (stamped), compiler-selection prerequisites and the compilation command inventory, each keyed on the existing `cmd_epoch`/`trace_deopt_epoch` or interned inputs; per-frame policy stamps and a deduplicated pre-tick freshness check; direct scalar load/store/`incr` for compiled and named operands when no observer, refusal, constant, confinement or alternative storage applies (C's `TclIsVarDirect*`); integer compare and truth fast paths; per-cell trace short-circuit. Runtime: allocation-free currency success path, direct expression variable reads, integer compare and truth fast paths. Measured (release, no LTO, N/10 scripts including startup): VM 2.5–4.4× and runtime 1.7–2.5× faster than at session start; startup VM 228→91 ms, runtime 147→35 ms. Still ~25–60× `tclsh` (proc call ≈280K VM instructions). VM lib 1194/271 and runtime lib 2298/107 failure-for-failure identical to the unchanged base. Open: frame teardown (~80K per VM call), double command resolution per call, name-based variable resolution, runtime body-word reads and `incr` through captured receivers, drive-loop per-instruction bookkeeping.

## VM/runtime debug and release validation

Third pass (7 November): entered-operation currency re-proofs now run only in debug builds (`VERIFY_CURRENCY = cfg!(debug_assertions)` in each engine); release keeps retained-refusal propagation and structural selection. Design: [`debug-and-release-validation.md`](../../design/runtime/debug-and-release-validation.md). Unpooled operations share one thread-local allocator entry instead of allocating per scope; the static-profile dialect projection gained a last-hit cache. Release instructions per iteration: VM empty loop 64.6K→43.5K, VM proc call 280K→206K, runtime empty loop 82K→70K, runtime proc call 209K→175K. Tests that assert re-proof refusals for a changed world are now debug-only (96 VM, 273 runtime). Parity, failure-for-failure against the unchanged base: VM debug (debug assertions on, every test built) 1194/271; VM release 1098/271; runtime release, one process per test, 2132 tests/107 failures; runtime with the switch forced on 107 failures, so the unpooled entry adds no failures. Release test builds have no warnings.

## VM/runtime per-call overhead

Fourth pass (7 November), release instructions per iteration: VM proc call 201.8K→138.4K, VM empty loop 43.3K→30.0K, runtime proc call 175.5K→155.2K, runtime empty loop 69.8K→61.4K. VM: actual string, name and name-policy protocols cached per actual profile; `VarId`-keyed maps and bytecode offsets use Fx hashing; link resolution no longer allocates a visited set; the procedure body selected for readiness is reused by activation; identical unpooled operation entries are shared (see [`debug-and-release-validation.md`](../../design/runtime/debug-and-release-validation.md)); visible command generations keep a reverse index, replacing two whole-table scans per call. Runtime: nested scopes share the inherited currency; release skips the entered-operation re-check after its refusal check; string, name and name-policy protocols are cached with the invocation dialect. Parity, failure-for-failure against the unchanged base: VM with debug assertions 1194/271, VM release 1098/271, runtime release 2132 tests/107 failures and runtime with debug assertions 2405 tests/107 failures, each test in its own process. Open: frame teardown layering (per-variable cleanup scopes), procedure body binding re-proof per call, runtime allocation churn (~500 frees per call).

## VM procedure binding memo and frame indexes

Fifth pass (7 November). A retained procedure body's command and procedure bindings are trusted in release while a binding stamp (a binding epoch advanced by every command, trace, namespace-resolver, compiler-cache and ensemble-export change, plus the command and trace epochs, current interpreter, profile and compiler generations) is unchanged since they last held; debug builds re-prove them every call and assert the memo agreed. Frame offset and `foreach` indexes are built once per live function instead of per activation. Variable destruction no longer enters the original context to drop an absent value. VM with debug assertions 1194/271 with no memo assertion, VM release 1098/271, failure-for-failure identical to the base. Release proc call 136.0K→132.2K instructions. The runtime build broken by the upstream `throw` native-compiler steps is restored by declining those recipes in the runtime body compiler; an empty `throw` type now publishes `TCL OPERATION THROW BADEXCEPTION`.

## VM frame teardown

Sixth pass (7 November): in release, saved-target cleanup whose currency is already the current interpreter's innermost live, reusable entry runs its work directly instead of re-entering the same entry and re-proving it (`SavedExecutionTarget::entered_in_current`). VM with debug assertions 1194/271, VM release 1098/271 and runtime release 2132 tests/107 failures, failure-for-failure identical to the base (the runtime run also covers the `throw` and `const` plan declines). Release proc call 132.2K→129.3K instructions; frame pop 24.6K→16.7K. The first variable retirement step is held inline, so a retirement that pushes no further step allocates nothing (VM debug assertions 1194/271, release 1098/271; proc call 129.3K→128.1K). Open: per-step arena re-validation (`state_mut`/`physical`) and the retirement step machine itself still cost about 10K for one plain local.

## Seventh pass: copies, refusal flag, lookups

- VM profile receipts hold an interned `&'static DialectProfileKey` per profile instead of a full key: `CompiledUnit` 2176→1120 bytes, `Frame` 4720→3664 bytes; proc call 136.1K→133.3K instructions at the same base (upstream compiler commits had moved the base from 128.1K to 136.1K). VM with debug assertions 1194/271.
- Runtime refusal flag: compilation state sits behind a cell whose mutable-borrow guard republishes a shared `Rc<Cell<bool>>` on release; currencies and refusal queries read it with one load. Weak-cell comparisons no longer downgrade a strong reference. Runtime release 2132 tests/107 failures and debug assertions 2405/107, identical to the base; proc call 155.2K→149.8K, empty loop 61.4K→59.0K.
- VM per-instruction lookups: the name world sits behind a cell whose every mutable borrow advances a generation; a frame remembers the generation, namespace token and actual profile under which its compiled namespace last proved current (debug re-proves and asserts), and the error-stack protocol joins the per-profile protocol cache. Formal parameter records are built once per declaration.
- VM dispatch resolves each command head once: the second lookup reuses the first key while command, binding, trace and name-world epochs, interpreter and profile are unchanged (debug looks up again and asserts).
- VM plain scalar locals (unobserved, bound only by their frame, no alias/pin/operation/static/element role, no Jim storage) retire through the arena's own driver without per-stage original-context cleanup, as C's `TclDeleteVars`.
- A shared per-thread empty placeholder value was tried and reverted: VM values belong to their interpreter's object context and string protocol, and another interpreter refuses them (53 debug failures).
- Verification: VM with debug assertions 1193/272 and release 1097/272 with no memo or stamp assertion; the one extra failure against the 271 base is `cmd_try::native_fixture_tests::original_try_source_without_actual_core_keeps_native_preflight_refusal`, which upstream's all-literal `format` folding (`bb7d85daa`) broke: it passes with that commit's registry files reverted, and the follow-up `aab0a9263` does not fix it.
- Runtime allocations: entered operations are stored inline with a per-thread serial instead of a shared entry allocated per scope, retired from the top of the stack; `NativeOriginalNameCell::check` keeps its refusal check and skips the selected-cell identity re-proof in release (its three refusal tests are debug-only). Runtime release 2129 tests and debug assertions 2405, both 107 failures identical to the base.
- Totals at this pass (release, instructions per iteration, against the same upstream base): VM proc call 136.1K→106.6K, VM empty loop 30.8K→28.3K, runtime proc call 149.8K→135.0K, runtime empty loop 59.0K→53.0K. Pedantic clippy reports nothing on the changed lines of either crate.

## Eighth pass: gates and determinism

- `scripts/perf/interp_instructions.py` and `scripts/perf/interp/*.tcl` measure per-iteration interpreter instructions under callgrind; the `interp-instructions` job in `perf.yml` builds a pull request's base and head on one runner and fails when a benchmark grows past 2%.
- The VM's instruction counts varied about 20% between identical runs: the compiler's source command table and variable namespace set hashed with a per-process random seed, so startup compile cost (and the sorting fed by their iteration order) differed between the two runs being subtracted. Fx hashing makes them deterministic; repeated runs now agree within 0.05%. `tcl-compiler` lib, one process per test: 10244 tests, 2515 failures against 2516 for the unchanged base, no new failure.
- In one process the `tcl-compiler` lib suite cannot finish: `dynamic_names::tests::bracket_depth_exhaustion_fails_closed_for_dynamic_name_facts` overflows its stack and aborts, and later tests exhaust memory; CI's nextest isolates both.
- CI already runs VM and runtime tests with debug assertions (nextest and `make runtime-rust-test` use the dev-derived test profile), so debug-only refusal tests and memo cross-checks are covered; nothing in CI exercises the release-only paths.
- The runtime alias-key test's object free callback touched thread-locals already destroyed at thread exit and aborted the whole test process; it now records nothing once they are gone, and the runtime lib suite completes in one process (2129 tests, 110 failures; 107 one-per-process).
- `cmd_try::native_fixture_tests::original_try_source_without_actual_core_keeps_native_preflight_refusal`: since upstream's `format` compilation changes, the fixture no longer needs native preflight, and without a genuine core it is refused one stage later, at `format`'s numeric input (`ScalarNumericInputUnavailable`). The test accepts either refusal; both prove the source never runs. VM with debug assertions 1196/269 and release 1100/269 with no new failure (three base failures fixed upstream); boxed source operands included.
- VM plain source operands are boxed: they exist only for logical eval and uplevel sources, and inline they pushed each boxed procedure activation past the allocator's small-size cache.
- Untraced exec-leave contexts no longer build a command-string object; the runtime skips its variable trace path (two operation scopes, the error-variable and precision hooks) when no script trace exists and no native hook covers the cell, and an entered scope no longer pushes an unpooled allocator over one that already leaves objects unpooled. Release instructions per iteration: VM proc call 106.6K→102.4K, empty loop 28.0K; runtime proc call 135.3K→126.2K, empty loop 53.0K→48.8K. VM with debug assertions 1197/268 and release 1101/268, no new failure.
- Release runtime test builds carried about 360 dead-code warnings from helpers whose tests became debug-only; each is now gated with its tests. Release builds 2129 tests and debug builds 2405, both warning-free.
- Three runtime tests fail since upstream commits after the last clean run, independent of this pass (they fail with this pass's runtime changes reverted): `cmd_list::tests::lset_bounds_follow_real_c_releases_and_current_jim`, `cmd_var::tests::captured_increment_receivers_match_actual_native_releases` (8.4 now reports "can't set" where "can't read" is expected) and `interp::native_compilation::tests::compiled_native_selection_precedes_argv_in_procedures_but_direct_eval_remains_late`.
- Wall clock against `tclsh9.0` at 50,000 iterations, best of three, startup included: the VM is 7–32× and the runtime 10–25× slower across the six benchmarks (previously 25–60×). The shipped release profile (thin LTO, one codegen unit) gains the VM 5–15% on most benchmarks; the runtime is within noise.
- Profile-guided optimisation on top of the release profile (trained on the same six benchmarks, so an upper bound): VM 14–34% and runtime 25–33% faster than the LTO build; against `tclsh9.0` the VM is then 5–21× and the runtime 9–17× slower. A shipping profile would need a broader training corpus, such as the Tcl test suites.

## Ninth pass: upstream-broken tests

- The three runtime failures bisect to `980fecce1` (`string insert` compilation), which changed which bodies the native compiler admits and exposed older faults; `lset`'s failure follows `318b07a90`, which added the List Set recipe for the VM only.
- Compiled `incr` of an element of a scalar looked its receiver up with the write purpose and reported `can't set "s(k)"`; every C release reports `can't read "s(k)"`. The indexed (procedure) path also reported the bare root. Both now use the release's increment read purpose and reporting name.
- The runtime body compiler refused the List Set recipe; it now declines it and `lset` runs as a command.
- C8.5's `eval`, and `namespace eval` of several words, pass `TCL_EVAL_DIRECT`, but the eval object protocol compiled every 8.5 source object, so `eval {set x [proc set args {}]}` set `x` where `tclsh8.5` calls the redefined command. The protocol now evaluates those 8.5 purposes directly, with direct source operands, in both engines; `tclsh8.5`, the VM and the runtime agree on nine `eval`/`namespace eval` forms. The runtime witness expected the direct result for every release; 8.6+ compile `eval`'s script and set `x`, as `tclsh` 8.6, 9.0 and 9.1 do.
- Runtime release 2133 tests and debug assertions 2409, 107 failures each, all in the base. VM release 1102/268, no new failure, three base failures fixed upstream.

## Tenth pass: compiler suite in one process

- `dynamic_names::tests::bracket_depth_exhaustion_fails_closed_for_dynamic_name_facts` overflowed its 2 MiB stack: SCCP's nested substitution walk kept each level's lowered module in an 8 KiB frame. The lowering now runs out of line with a boxed module, and the test fits in 1 MiB.
- `depth_guard::tests::deep_namespace_eval_lowering_fits_the_budget` overflowed in release builds only: the boxed hook lowerers were inlined back into the structured dispatcher (10.5 KiB frame, about 25.7 KiB per nesting level against the 24 KiB budget, which was measured in `dev`). The boxing helpers stay out of line.
- `optimiser::original_report::tests::neutral_body_reports_cannot_rebind_across_actual_evaluator_hosts` fails (as in the base); its `assert_eq!` formatted two analysis capsules past 12 GiB. It now compares without formatting and fails in 0.4 s.
- The suite then exhausted memory through two causes. Failing assertions that printed a `SourceInvocationBinding` wrote 130-343 MiB each (3.4 GiB of captured output in total); its `Debug` now prints the dispatch outcome only (30 MiB in total). `analyser::commands::tests::depth_far_past_cap_still_emits_e207_exactly_once` (2000 nested `if`) peaked at 7.7 GiB: nested declaration layouts and statement copies deep-copied word and argument vectors whose braced body words carry the whole nested body. Those are now shared slices: 7.7 → 2.0 GiB, 98 → 85 s.
- The `tcl-compiler` lib suite now completes in one process (release, four threads): 10,247 tests, 7,781 passed, 2,464 failed, peak 8.7 GiB, 416 s. Against the earlier per-process list, 11 failures are new; four pass alone (cross-test interference in one process) and seven fail identically with these memory changes reverted, so they come from concurrent upstream changes: `command_binding::tests::trusts_proc_binding_true_for_untouched_proc`, `trusts_proc_binding_unaffected_by_unrelated_rename`, `an_absolute_only_method_body_leaves_no_frame_opacity`, `command_binding::declaration_flow::tests::conditional_loop_indexes_and_appends_retain_source_events`, `analyser::diagnostics::fp::sh::fp_sh_15_namespaced_rename_indirection_fires_s102`, `analyser::authenticated_report::body_correspondence::owner_controls::original_aliases_keep_both_actual_roles_at_the_shared_declaration` and `unit_scope::tests::an_uplevel_body_inside_a_catch_body_is_not_reattributed`.
- The deep `if` analysis still takes 85 s: walks beyond the 64-level body cap continue to visit every level.

## Eleventh pass: startup

- `origin/work` no longer compiled the runtime: `2a210c57b` added `EnsembleImplementationFamily::Encoding` and the runtime's stock-family restore match did not cover it. The runtime keeps `encoding` as its own builtin, so that arm reinstalls it.
- Startup instructions for `puts hi` (release, callgrind): VM 372M → 286M, runtime 160M → 89M. Wall clock, median of 15: VM 83 → 70 ms, runtime 35.5 → 29 ms (`tclsh9.0` 6 ms).
  - Registry assembly turned the same few hundred authored requirement strings into version ranges about 12,000 times, each validating its bounds by evaluating a requirement (41M). Ranges are memoised per spelling, bounded.
  - `Version` compares a key parsed once at construction instead of reparsing both spellings per comparison.
  - Every compilation entry copied the interpreter's whole command table (about 1,700 rows); the VM memoised the table but cloned it per entry. `NativeCompilationEntry::commands` is now a copy-on-write `NativeCompilationCommands` that shares one table.
- The VM's remaining startup is mostly compiling its auto-load bootstrap (143M): source command-binding analysis builds the initial command world from the whole registry for each compiled script (about 20M each), the same per-compile cost item 8 covers.
- `tcl-codegen` lib before and after the command-row change: 585 passed, 111 failed, the same tests. VM lib: 1102/268; four base failures fixed upstream and one new, `interp::native_namespace_origin_tests::original_namespace_origin_c85` (8.5 lookup errors now report errorCode `NONE` where `TCL LOOKUP COMMAND name` is expected), from the concurrent lookup-error changes, not from this pass.

## Twelfth pass: broader benchmarks

- `scripts/perf/interp/` gains `string_ops`, `list_ops`, `expr_arith`, `dict_ops` and `oo_method`: each runs inside a procedure on bounded data, and every engine (VM, runtime, `tclsh` 8.6 and 9.0) gives the same result. The `interp-instructions` gate measures them with the rest.
- Release instructions per iteration (VM / runtime): `string_ops` 112K / 1,336K, `list_ops` 133K / 721K, `expr_arith` 72K / 132K, `dict_ops` 157K / 1,630K, `oo_method` 184K / 129K. Wall clock against `tclsh9.0` at 50,000 iterations, VM / runtime: string 21× / 238×, list 16× / 79×, expr 33× / 49×, dict 55× / 582×, TclOO 58× / 37×.
- The runtime evaluates a loop body by reparsing and re-selecting each command's native invocation every iteration; ensemble dispatch dominated `dict_ops`. Stock ensemble checks cloned the whole configuration to compare it (`EnsembleToken::with_config` now reads it in place) and builtin visibility re-queried the registry surface on every dispatch (now memoised per name for its version, profile and registry): `dict_ops` 1,630K → 1,366K, `string_ops` 1,336K → 1,124K, `list_ops` 721K → 663K. The remaining gap is the per-iteration reparse and native selection, item 9.
- Runtime release 2133 / debug 2409, 108 failures each. The one beyond the base, `builtins::tests::native_expression_and_increment_follow_selected_numeric_towers` (8.4 `expr {-(-9223372036854775808) < 0}` raises `integer value too large to represent`; `tclsh8.4` gives 1), fails identically on a runtime built before this pass, so it comes from the concurrent 8.4 expression changes.

## Thirteenth pass: failure backlog triage

Failures grouped by panic site and message shape (release builds, current `work`):

- Runtime lib (108 of 2133): no dominant cause; spread over about 60 test modules. Small clusters: seven `Option::unwrap()` on `None` in fixture setup, three `EMPTY.with(Cell::get)` thread-local probes, two `host.state_calls` counters, and Jim comparison witnesses whose expected bytes come from `jimsh` (not installed here).
- VM lib (268 of 1370): 13 `command requires a genuine native expression provider`; about 18 `NativePreflightRequired` admission refusals where the fixture expects compilation; about 13 `CommandProtocolUnavailable` refusals; 18 in `cmd_package.rs` (package loader witnesses). The rest are single `left == right` witness differences.
- `tcl-codegen` lib (107 of 696): 55 in `inlining`. Their fixtures built units from the profile-less default registry, which since `c9d93b82a` analyses an authored `proc` as a declaration, so every fixture found no procedure; `aab378740` builds them under the `tcl9.0` profile (111 → 107, none new). The remaining inlining failures assert that a body is spliced and it no longer is, a change in inlining behaviour rather than fixture setup. Four `NativePreflightRequired`, three `complete original Logical source input`.
- `tcl-compiler` lib (2464 of 10247): led by `analyser::diagnostics` (339), `analyser::handlers` (89), `cfg_builder::global_write_info` (68), `command_binding::tests` (68), `lowering::tests` (60). 180 are `Option::unwrap()` on `None` and 61 `authored fixture body … absent`, the same profile-less fixture pattern as `tcl-codegen`; upstream is moving fixtures to profiled registries (`c9d93b82a`).

## Fourteenth pass: release tests and PGO

- `make runtime-rust-test-release` and `make vm-test-release` run each unit suite in the release profile, the paths shipped binaries take (debug-only currency re-proofs are skipped and their tests gated out). The runtime CI job runs the release suite after the dev-profile one; the manual VM workflow runs both.
- VM debug re-proofs are kept observationally pure where release has a defined result ([rules](../../design/runtime/debug-and-release-validation.md#keeping-debug-re-proofs-pure)): a failed 8.4 formatter is reported before them, cleanup re-proves its saved interpreter, and a compile-service change is left to bytecode freshness. The VM lib suite now fails the same tests in debug and release. Open: profile, host, context and pack changes, and withdrawn worlds, still refuse only in debug; their tests stay debug-only. `fresh_try_return_cannot_pop_a_stale_directly_invoked_proc` now runs in release too and fails there, as `stale_coroutine_teardown_does_not_run_queued_injection` already did, on the `native private errorInfo result` refusal when a stale frame logs its error.
- `make pgo-engines` (`scripts/perf/pgo_build.sh`) builds `tclvm` and the runtime script runner for the host with profile-guided optimisation, trained on every benchmark in `scripts/perf/interp/`; it takes about 22 minutes. Against a plain release build of the same commit, wall clock at 50,000 iterations: the VM is 16–28% faster and the runtime 22–33% faster. The profile is trained on the same benchmarks, so these are upper bounds.
- Shipped release binaries do not run the interpreter on a hot path: the `tcl` CLI reaches the VM only through SpecTcl spec hooks, and neither `tclvm` nor the runtime runner is a release artefact. Release PGO would chiefly speed analysis, which needs an analysis training corpus (LSP and CLI workloads) and native training runs per target; the cross-compiled riscv64 and Windows-arm builds cannot collect their own profiles. Release wiring is left as a decision.

## Fifteenth pass: VM per-call cost

- A `proc_call` iteration (about 100K instructions) is now a long tail of small memoised checks rather than one hot spot; the procedure return's unwind and frame teardown are about a quarter of it.
- After every instruction the VM re-ran the activation freshness query (about 300 instructions, 19 times per `proc_call` iteration). The drive loop now records where the top frame was last found fresh: profile and compiler generations, native policy inputs, name-world generation, namespace context and execution profile. It skips the query while those are unchanged. Debug builds still run it and assert that the skip agreed. Release instructions per iteration fall 1.0–6.0% on every benchmark: `dict_ops` and `proc_body` −6.0%, `expr_arith` −5.3%, `empty_loop` −5.1%, `proc_call` −1.7%.
- VM lib: release 1102/268 and debug assertions 1198/268, with no skip assertion fired; the one failure outside the base is the upstream `original_namespace_origin_c85`.

## Sixteenth pass: runtime per-call cost

- Each runtime ensemble dispatch snapshotted its token's configuration by cloning it, subcommand map included. `EnsembleToken` (`tcl-cmd-core`) now keeps the configuration in an `Rc`; `config_shared` hands out that snapshot and reconfiguration replaces the `Rc`, so a snapshot still never observes a later change. Runtime `dict_ops` −11.6%, `string_ops` −11.4%; the VM is unchanged (1102/268).
- Every runtime dispatch re-selected its native invocation: registry facts, the spec's compiler choice and its bodies' contexts, about 40K instructions per command. These depend only on the dialect, registry, spec, identity, argument words, shapes and context, and are memoised per interpreter under a bound; command lookup, execution traces and worker replacement are still decided by each dispatch, and their verdict is part of the key. Runtime `list_ops` −14.9%, `dict_ops` −9.7%, `string_ops` −9.2%, everything else −0.4% to −1.4%.
- Since the broader benchmarks were added (instructions per iteration): runtime `dict_ops` 1,630K → 1,104K, `string_ops` 1,336K → 909K, `list_ops` 721K → 559K. Wall clock against `tclsh9.0` at 50,000 iterations, VM / runtime: string 26× / 219×, list 18× / 74×, dict 55× / 413×, expr 30× / 47×, TclOO 61× / 38×, procedure call 20× / 21×.
- The runtime's remaining gap on string, list and dict work is that it reparses each loop body and redispatches every command per iteration where the VM runs compiled bytecode. Runtime release 2133 / debug 2409, 108 failures each; the one beyond the base is the upstream 8.4 numeric-tower test.

## Seventeenth pass: shared naming completion

- Duplicate name joiners in the runtime (`command_fqn`'s Jim branch, TclOO variable reports, ensemble-object and stock-ensemble targets) and the VM (TclOO variable reports, Jim namespace retirement prefixes) now use the shared owners: `native_qualified_inventory_report_bytes` through `Namespaces::qualified_member_report`, `rooted_member_key_bytes` and `jim_global_variable_key_bytes`.
- The runtime's script-facing namespace lookups (`find_namespace_id`, the `find_namespace` state traits) resolve a C name through `namespace_address_components`, the owner `namespace eval` creation already used; Jim and an unissued profile keep the table walk, and fixed bootstrap names (`::tcl::mathfunc`, `::oo::*`, stock ensembles) use it directly. The VM already routed through `namespace_address_from_native_bytes`. Runtime release 2133/107 and debug 2409/107, none new.
- The audit's open questions now have C oracle answers in `evidence/tcl/naming-runtime-audit-open-questions.md`:
  - A Tcl NUL never cuts a namespace, command or variable name in any release. The earlier impression that 8.4/8.5 cut namespace names came from `\x00b`, which those releases read as `\x0b`.
  - `namespace which -variable` answers declared-only variables and not elements; `info exists` and `namespace upvar` reach elements. All engines agree once NUL cases are excluded.
  - Imports, `namespace origin` targets and ensembles do not survive delete-and-recreate under the same name, and a procedure keeps reporting the namespace it ran in. All engines agree.
  - Through an `upvar` link into a deleted namespace only the store reports `upvar refers to variable in deleted namespace`; reads and unsets report `no such variable`. 8.4 `incr` reads first and so reports the read; 8.5 on reaches the store.
  - An unset that reaches a variable entry with no value (declared, linked, or a compiled local already unset) fails at the unset itself: `TCL UNSET VARNAME` from 8.6. Only a name with no entry reports `TCL LOOKUP VARNAME <name>`. 8.5 already tags an unset of a missing element `TCL LOOKUP ELEMENT <key>`, and nothing else.
- The shared `report_native_variable_diagnostic_at` applies these rules, and both engines' unset paths report the unset stage once they reach a cell. Before, the runtime reported the store message for every operation at 8.4/8.5 and refused the script at 8.6+, and both engines gave `TCL LOOKUP VARNAME` for every scalar unset miss. Both engines now match every non-NUL row of the evidence at every release, except one VM row below.
- Two engine gaps remain:
  - NUL storage. Both engines keep a Tcl NUL as a raw `00` byte on some paths and as `C0 80` on others, so the C `CString` extents in the naming owners cut names (runtime `proc "p\x00q"` registers `p` at 8.4/8.5/9.0/9.1, `namespace eval "a\x00z"` creates `::a` at 8.4) and equal strings can compare unequal (VM `string equal "\x00" [binary format c 0]` is 0; the runtime refuses that script). Only the runtime's 8.6 profile uses the native escaped-text path. Fixing this means choosing one representation for C profiles in the value layer, which `docs/design/runtime/c-extension-abi.md` currently records as one byte. Since fixed: see the eighteenth pass.
  - At 8.4 and 8.5 the VM lets `catch {set y 3}` in a script evaluated in a procedure's frame (`eval`, `uplevel 0`, an 8.4 `switch` arm) store through a link into a deleted namespace. The same store compiled in the body, or `eval {set y 3}` without `catch`, is refused, and 8.6+ refuses all of them; the failing path does not reach `check_captured_update_with_errors`.
- The VM command-line runner panics when a script's final result is not valid UTF-8 (`tcl-vm-cli/src/main.rs`).
- Native byte/cell equivalence for C extensions is bounded by the NUL representation above and the ABI document; F5 behaviour still needs appliance evidence.
- The runtime/VM naming contract now lives in `docs/design/runtime/naming-owners.md`; the 13 October runtime consumer audit it replaces is removed from this directory.
- Naming witness triage (item 4 of the shared-naming close-out):
  - The dead-link rule also covers an element of a deleted array: only the store reports `upvar refers to element in deleted array`. The shared owner applies it; the runtime matches tclsh on every such row at every release.
  - Thirteen Jim witnesses (nine runtime, four VM) failed with `invalid command name "namespace import"` (and `upvar`, `info`, `delete`, `origin`): the tests built a native-core interpreter, which installs none of Jim's scripted distribution, and compared it with jimsh, which loads it. They now install it explicitly. The VM's Jim `exists` also refused its `-command`/`-proc`/`-alias` selectors, which the helpers call; it now implements them.
  - VM `namespace origin` on a missing command at 8.5 now carries `TCL LOOKUP COMMAND <name>`; 8.5 tags that miss although its dispatch miss is `NONE`.
  - Lib suites after this round: runtime release 2133 tests, 107 → 97 failures; VM 1370, 269 → 264; none new in either.
  - Remaining VM gaps found on the way: the Jim alias-cycle guard is not reached once the scripted `namespace origin` is installed (jimsh never finishes that query either, so its witness now drives the native origin query); and 8.4 `incr` reports the element miss instead of `no such variable`. A read through a link to an element of a deleted array now reports `no such variable` at 9.0/9.1, as C does: deleting the array clears its default before freeing the table.

## Eighteenth pass: NUL storage

- Both engines now keep a Tcl NUL as `C0 80` for C releases, as C does, and read `C0 80` back as a NUL wherever they need host text. `docs/design/runtime/naming-owners.md` records the rule and where each engine applies it: shared `host_text_bytes`/`host_decoded_bytes` and `RawString::unicode`; the runtime's literal path in every C release, `subst`, and every `new_str`/`new_string`; the VM's code generator, `format`, compiled `string map`, `encoding convertfrom` and the new `ValueOps::new_text` for character-level string results; the folded `format` literal; channel output and `env` writes.
- A raw `00` byte from a C caller or written raw in the source stays raw, as in C. The VM's raw-NUL witness tests rely on that, which is why its generic `new_string` is left alone.
- Every row of a NUL probe (literals, `\u0000`, `\0`, `format %c 0`, `subst`, `expr`, `string` subcommands, `encoding convertfrom`, `regsub`, arrays, `split`, `append`, `concat`, `lsearch`, `switch`, procedure and namespace names) now matches tclsh 8.4–9.1 in both engines, except a VM `dict get` with a NUL key, which aborts silently as it did before. The battery's NUL rows match in the runtime; in the VM a compiled variable name decoded from an escaped NUL is still stored raw. `puts` of a NUL writes a `00` byte in both engines; before, the runtime wrote `C0 80` at 8.6 and the VM wrote `??` or cut the output.
- Known difference: Tcl 9 sorts a NUL first in `lsort -ascii`; both engines compare stored bytes, which is the 8.x order.
- The two NUL rows recorded as divergences in `runtime/rust/tests/pkga_extension.rs` now match C Tcl's results; that test's remaining failures (a missing `PKGA FAIL` error code and twelve unreleased objects) predate this work.
- Suites against the same tree without the change: runtime release 2133 tests, 97 failures; VM 1370, 264; `tcl-codegen` 696, 107; `tcl-registry` 2025, 13; `tcl-cmd-core` all pass; `tcl-syntax` the same four failures. None new.

## Nineteenth pass: VM witnesses on their real engines

- Most of the remaining `NativePreflightRequired` and package witnesses built a Tcl 9.0 core and then re-pinned the profile, so the compiler's prerequisites, the package protocol and the pre-provided packages all stayed 9.0. They now build the selected engine (`native_fixture::interpreter`, plus the scripted distribution for Jim). The package protocol follows the actual engine, so after a 9.0 engine is re-pinned to 8.6, `package require p 1.2` still accepts `1.2+platform`, as tclsh9.0 does.
- `oo` bootstrap no longer provides `tcl::oo` 1.3.1 on every release; the core's own package rows provide it, so 8.6 has `TclOO` 1.1.0 alone, as tclsh8.6 does. `::oo::version` and `::oo::patchlevel` now come from the release's `tclOO.h` (`TclVersion::tcloo_version`): 1.1.0 for both on 8.6, 1.3 and 1.3.1 on 9.x.
- A compiled procedure's bytecode is retained on its body object, not on `ProcDef::body`; the dictionary epilogue witness reads it there.
- TclOO witnesses: external dispatch now takes the export flag from the first record naming the method (body-less `export`/`unexport` records and `oo::abstract`'s private factories included). The TclOO String-stage witnesses expected a host integer formatter call that C8.6–9.1 never make (`TclFormatInt`); they now assert there is none. VM lib 163 → 136 failures, none new. Still open: C compiles `self n` to `self namespace`, but VM method bodies take the IR path, which never emits `TCLOO_SELF`, so `self n` stays ambiguous (`helper_cpp_executes_only_the_actual_method_frame_and_original_words`).
- Command and exec witnesses: most re-pinned a 9.0 core and now build the selected engine. VM fixes: C8.4 `Tcl_GetInt` keeps the low 32 bits (`uplevel 2147483648` is a bad level), the compiled namespace `string index` copies a counted resident byte, Jim `apply` no longer spells its lambda for a Tcl errorInfo frame, and live `-errorcode`/`-errorinfo`/`-errorline` on a successful completion follow `-code`/`-level` (`Tcl_GetReturnOptions`), so swallowed reads and failed read traces keep their code. VM lib 136 → 115 failures, none new; integration 147, unchanged. Still open: C8.6 `linsert` takes the inline `LREPLACE4` path instead of its list/concat burst (the original shimmers to a list); C8.5 does not compile `string {*}{equal} $a $b` to `streq`; Jim `tailcall` resolves its command after the caller frame has gone (`namespace current` in the target is refused); the Jim error stack does not hold the procedure argv after `lassign $name first [error STOP]`; C8.5 `array get` reports `TCL READ VARNAME` for a failed element read trace where tclsh8.5 keeps the trace's own `NONE`.
- VM lib: 1370 tests, 251 → 222 failures, none new. Still open in this group: `array exists` on a name with a NUL (its worker compiler sees no UTF-8 literal and leaves the entry unresolved), and the sixteen `array default` usage rows (no nested ensemble worker in the compilation entry).
- The VM no longer refuses Jim's original `namespace import` helper. It runs the helper body as an ordinary activation; the activation records each `exists -alias` hit and refuses a repeated alias (`Vm::observe_original_jim_import_alias`, `rust/tcl-vm/src/interp/native_jim_import.rs`), where jimsh never returns. Its witnesses are the runtime's recorded `native_jim_import_source_completion` rows. The Jim `namespace origin`/command-query witnesses, both package import witnesses and the imported `info commands` inventory witness (which now installs `nshelper` as jimsh does) pass.

## Twentieth pass: runtime witnesses against tclsh and jimsh

- Runtime fixes, each checked against tclsh 8.4–9.1 or recorded jimsh output: the 9.0 clock ensemble maps all seven members, and the registry gives the 9.0/9.1 `add`/`format`/`scan` workers their compile hook, so deleting one no longer leaves an unknown hook that stops compilation; Jim `info aliases` omits `$child alias` commands; an append to a missing element of an array with a default compares the published value without the default; a method may delete its own object (its namespace is dying, not dead); a compiled `upvar` to an element of a not-yet-existing array keeps its alias; Jim `lsort -stride` groups belong to the interpreter's object context; only C 8.4 strings ask the host for an integer formatter; a failed `try` variable binding is installed as already logged; a `regsub -command` prefix stays a list; 8.4's compile check asks which command a head word finds (the registry's `compile_84` takes a `compiles` predicate) so a host command over `set` or a traced command is not compiled; class factories take their export state from the first record along the chain, so `oo::abstract` classes refuse `new` and `create`.
- Witness fixes: Jim witnesses install the scripted distribution jimsh loads (and Jim's scripted `binary`); witnesses captured through Tcl_EvalObjv evaluate the object vector instead of calling the command; post-refusal reads use the owned-storage observer; expectations corrected to tclsh where it disagreed (`binary encode uuencode -maxlen 2147483648`, `filter {}` appending in 9.x, unexported property getters, 8.4/8.5 package conflicts without an error code, 8.4 compiling `**` as an error, the stale import-helper and abstract-class refusals).
- Runtime lib, release, one process per test: 2134 tests, 93 → 54 failures, none new (one through the admitted GCC 13.3 libtcl8.4.a reference build). VM lib and integration suites show no new failure (the registry clock hooks are shared).
- Still open after this pass: see the twenty-first pass.

## Twenty-first pass: runtime witnesses against the C sources

- Runtime fixes: a child alias publishes `AliasCreate`'s token as the caller's result and leaves the child's result alone (measured 8.5+ refcount rows); object teardown completes under a pending first cause, skipping only the destructor; a failed original-argument scope entry retains its cause; bootstrap allocates `errorInfo`/`errorCode`/`tcl_precision`/`env`/`tcl_platform` in frame 0 (`TCL_GLOBAL_ONLY`); a declared compiled local selected as an alias target is bound rather than panicking; an unset through a missing frame refuses; C8.4 keeps `ERR_IN_PROGRESS`/`ERROR_CODE_SET` until the next outermost evaluation; Rust-authored formals derive C's compile hook (`args` only), so renaming such a proc in 8.5 no longer poisons the command-entry epochs; compiled `try` resets the error episode at each `END_CATCH`, so handler and `finally` errors log as tclsh 8.6–9.1 do (`tests/data/native_compiled_try/errorinfo.{tcl,expect}`); Jim `info args`/`body` refuse a non-procedure in jimsh's words.
- Witness fixes against C: `Tcl_DeleteCommandFromToken` runs `deleteProc` before `Tcl_DeleteHashEntry`; `ObjectNamespaceDeleted` (the early delete proc) squelches the cached name while an `eval` context is live; `CleanupVar` expunges undefined class variables when the method link retires; `TclEvalEx` clears `ERR_ALREADY_LOGGED` as it returns. Witnesses that change and restore the context run that mode only under `VERIFY_CURRENCY` (debug-and-release-validation.md); a refusal is a terminal first cause, so probes that refuse run after the positive work.
- Design calls: the Jim deep-import invokes through the 200-binding chain assert the runtime's documented native-stack bound (128) where jimsh allows `JIM_MAX_EVAL_DEPTH` (2000); the Jim `namespace info` witness compares a replaced `lmap`/`string cat` with the recorded jimsh rows (code 0); the observer-refusal witness asserts debug's stale refusal and release's C-like trace error.
- Runtime lib, release, one process per test: 2134 tests, 54 → 24 failures, none new; VM lib and integration suites show no new failure (the registry gained a Jim info message). Still open: C8.4 `NaN + 1` keeps the seeded `errorCode` where tclsh8.4 sets `ARITH DOMAIN`, and `"bad" ? 1 : 0` leaves no expression error stage; Jim command-cache namespace reference count (no +1 observed); Jim scalar-adoption host-state witnesses; child completion capture loses its private error-info header under a host refusal; stock nested ensemble refusal; a rename source rebound by a callback; the iRules `matches` witness refuses its Boolean producer; native append, body-artifact and quiet-dictionary boundary witnesses; container cleanup mode 3 frees nothing in release only; the 8.6 safe-child `clock format` (needs `clock.tcl`); two Jim expression witnesses need `TCL_LSP_JIMSH`.

## Resource integrity and next work

A prior cleanup followed an alias and removed13 tracked compressed fixtures; all were restored from Git with original hashes before any test/merge. No results were produced with them missing. `/tmp/lsp-failed-merge-recovery-1640/source-fixtures-restored.json`. Source aliases and tracked fixtures must never be treated as disposable artifacts.

Sparse checkout excludes exactly114 Git-backed historical archives; all128,890 other tracked paths remain present. Rehydrate any exact archive a required gate needs. Historical test ELFs/results remain preserved. Completed public probes and144 old private dependencies are losslessly archived under `/tmp/completed-public-probe-archive-20261104` and `/tmp/lsp-cache-recovery-2128`; restore receipts identify original bytes. Old normal Cargo caches can be regenerated and their exact bytes are not promised: `/tmp/lsp-native27-unused-normal-cache-retirement.json` records719 unused .rlib/.rmeta files retired after comparison with the actual current build graph. No current graph artifact, source or test ELF was removed. The failed WASI package was then cleaned/rebuilt. An unused newly downloaded full-Chromium cache was retired; later browser validation must provision its actual executable.

Stopping sequence: the autoload repair and first/repeated-query/source-currency verification are complete. Commit current status and bounded receipt, fetch/merge/push all reviewed work, then stop the publisher and agents. Core45, VM11, both SpecTcl failures, counted-method/pattern ownership, full gates/packages and release performance remain recorded for a later session. No PR, merge, tag or release is authorised by this pause.

Private stopped-work checkpoints: `/tmp/spec-hook-two-failures-stop-handoff/HANDOFF.md` records the emitter collision and unresolved CR branch; `/tmp/counted-oo-core-private/DO_NOT_ADOPT.txt` marks the incomplete counted-OO integration. No partial candidate is adopted. The final autoload build succeeds with two existing Compiler dead-code warnings; full strict gates remain open. The prior Core45 ENOSPC result still has zero executed tests. Historical diagnostic/failed ELF bytes are losslessly preserved under `/workspace/tmp/final-autoload-historical-elf-preservation`, `/workspace/tmp/autoload-before-republication-preservation`, `/workspace/tmp/autoload-republication-failure-preservation` and `/workspace/tmp/autoload-diagnostic-elf-preservation`; regenerable unused normal caches were retired separately.

## Superseded plan header, 23 November 2026

The owner replaced [plan.md](plan.md)'s catalogue-driven header with a goal, scope, rules and working order. The old header, kept as written:

> The source/role audit is complete for **110,709 tracked baseline paths**, with explicit current-source annexes and zero unexamined paths. The reconciled catalogue contains **1,321 caller migrations**, **377 shared-owner repairs/extensions** and **101 metadata/target-schema changes**: **1,799 semantic code changes**. There are separately **305 validation-code repairs** and **54 authored-documentation corrections**, making **2,158 confirmed required changes**. The exact catalogue records integrated/partial/remaining status separately. Examined requirements and original/provider provenance questions remain separate.
>
> Searchable report · Full JSON catalogue · [Current validation](current-state.md) · [Implementation obligations](implementation-ledger.md)
>
> Active priority is every LSP consumer plus its necessary shared Compiler/DB/Registry owners. Follow exact catalogue units for complete source/configuration/provider/selection and typed readonly/transform purposes. Runtime/VM and BIG-IP migrations and dedicated suites are deferred, with existing changes/results preserved. Uncovered BIG-IP behaviour uses the user's Tcl8.4 working assumption, separate from measured evidence. Parallel implementation covers original declaration/source geometry, genuine method/provider context, exact cursor/source roles, source-action/proposal currency and generic editor/project adapters. Do not repeat a provisional audit or count helpers/unchanged dependencies as migrations.
>
> Root owns Git, integration, shared tracking and build freezes. Give parallel implementers bounded source/API ownership; coordinate shared files and never share a Cargo target across simultaneous builds. Follow repository environment/worktree owners and use one Cargo job where required. Commit and push coherent reviewed development work about every 15 minutes, with failures/unexecuted checks explicit.
>
> Keep written source, evaluated names, namespace identity, command slots, live command identity, variable places/cells and display text distinct. Shared owners retain original bytes, spans, complete configuration, source ownership, namespace/frame/interpreter context and lifetimes/generations. A display string cannot reconstruct identity. Source advice grants no Native execution, physical cell, entered frame, absence, edit/optimisation authority or normal completion. Repair missing owner transport instead of weakening guards or adding String inverses.
>
> For oracles, use original C Tcl 8.4.20/8.5.19/8.6.18/9.0.4/9.1.0, matching ORIGINAL init.tcl/Tcltest/support, and latest upstream Jim identified at execution. Existing 5bac7c99 evidence stays bounded to its capture. Record question, exact input/controls, provider/surface/reached phase, source/executable/library/harness hashes, argv, complete channels, exit/completion and limitations. Derive conformance expectations from actual oracle results.
>
> Current counts, original controls, build/source/artifact bindings, actual provider captures, red/unrun gates and next actions are maintained in [current-state.md](current-state.md). Report progress against the audit every30minutes. No source review, compile check or assumed provider behaviour supplies ordinary execution, issue acceptance or repository-gate completion.
>
> Review methods against procedures in the per-function pass: method bodies currently get no SSA, so SSA-driven diagnostics are silent in them, and procedure code after an unproven call stays unlowered. Give both unit kinds the same pass; see the [signed scan and precedence handover](handover/signed-scan-precedence.md).

Decisions that superseded it: the catalogue is frozen and re-mapped (plan item 96); `work` has no release target; histories are reconciled (plan item 235); the fixed 15- and 30-minute cadences are dropped. The "Scope and publication" section above predates these decisions.
