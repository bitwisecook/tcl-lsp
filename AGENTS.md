# AGENTS.md — development guide for AI agents

tcl-lsp is a Tcl language server and toolchain: a native Rust workspace under
`rust/` (`[workspace] members` in `Cargo.toml` is the list) that builds the
released binaries — `tcl-lsp-server`, `tcl`, `f5-query`, `tcl-mcp` — plus
editor integrations under `editors/` (VS Code, Zed, JetBrains, Neovim, Emacs,
Helix, Sublime) and the WASM runtime the compiler targets under
`runtime/rust/`. It covers Tcl 8.4–9.1, F5 iRules/iApps, and the EDA dialects.
`rust` is the only active branch; `legacy-py` is a locked archive — never
branch, merge, or tag from it.

Orientation: the crate map and dependency direction in
[project-layout.md](docs/design/contracts/project-layout.md); the compiler
pipeline in [compiler/architecture.md](docs/design/compiler/architecture.md);
what good Rust looks like here in
[engineering-guide.md](docs/design/rust/engineering-guide.md); terms in
[GLOSSARY.md](docs/GLOSSARY.md); every document indexed from
[docs/design/README.md](docs/design/README.md) and
[docs/kcs/README.md](docs/kcs/README.md).

## Gates before every push

For the active name-handling work on `work`, the user explicitly authorises
regular development pushes before these gates are green. Keep failures and
unexecuted checks explicit in the active tracking documents. All required
gates must pass at the PR stage; this exception does not authorise merging.

Commit coherent, reviewed changes regularly, including their current contracts,
experiment indexes and tracking updates. Keep the repository lean: record Tcl
observations as minimised [execution evidence](docs/design/contracts/tcl-execution-evidence.md)
(the script that ran and the result the question depends on, with a shared
fixture for a common harness), never as archives, raw logs, whole
configurations, build outputs, run receipts, scratch mirrors or progress
snapshots. Do not record content hashes unless the hash is what was measured. Questions that need a BIG-IP appliance are asked and answered only in
[`evidence/bigip/questions/`](evidence/bigip/questions/README.md) ([how](evidence/bigip/README.md)). Before pausing or handing off, record
the current obligations, exact validation/evidence paths, blockers and next
actions in the project's active coordination documents. Keep these documents
as a current snapshot; git records the sequence of completed changes. Coordinate
shared-file ownership before committing subagent work. A local checkpoint does
not waive the gates required before publishing.

```
make rust-check     # fmt + clippy + xtask drift gates; mirrors CI's rust-check worker
make prep-pr        # format + codegen + lint/typecheck + smoke tier
```

- `rust-check` is the minimum for Rust-only changes; `prep-pr` is the gate
  before every `git push`. Fix failures, never skip them; commit the
  formatting `prep-pr` applies and re-run.
- **CI carries the deep suites.** Rebase on `rust`, run `prep-pr`, open the
  PR, subscribe to its activity, fix forward. Do not block on the full suite
  locally. To reproduce a deep-tier failure: `make test` (workspace,
  extension, runtime port, Zed query check), `make test-spectcl-compat`, and
  for the browser host `make lsp-server-wasm` then `npm run test:web` in
  `editors/vscode`. Emacs runs nowhere in CI — touch `editors/emacs` only
  with `make test-emacs`; its eglot semantic-token repaint failure is an
  upstream xfail (#333), never chase it. The JetBrains plugin's Kotlin suite
  runs only in the tag-only `build-jetbrains` job (it needs the multi-GB
  IntelliJ SDK), so touch `editors/jetbrains` only with `make test-jetbrains`.
- **Fuzzing is always manual.** Campaigns and fuzz-shaped tests
  (generator-driven or seeded-random bodies) are `#[ignore]`d into
  `make test-exhaustive` regardless of speed; deterministic fixed-input tests
  covering the same code stay in CI. `#[ignore]` has that one sanctioned use,
  always with a reason string; xfails never ship.
- Capture long gate output with `tee` to `/tmp/<gate>-<branch>.log` and
  `grep` it — a `tail` loses mid-run failures.

Tiers, policies, and the CI redundancy contract:
[test-tiers-and-ci-gates.md](docs/design/contracts/test-tiers-and-ci-gates.md).

## Environment

- Rust floating `stable` (`rust-toolchain.toml`), Node 26+, then
  `make install-test-deps` (it installs Corepack, which Node no longer bundles,
  and runs `corepack enable npm`). Remote agent sessions
  get all of it — toolchains, Wasmtime / Binaryen / wasi-sdk, the Tcl 8.4.20
  / 8.5.19 / 8.6.18 / 9.0.4 / 9.1.0 and Tk trees under `tmp/`, tcllib 2.0 —
  from `.claude/hooks/session-start.sh` before the first instruction; never
  `apt install` by hand. Versions and their owners:
  [development-environment.md](docs/design/contracts/development-environment.md).
- On macOS, run `make ensure-rust-deps` before a WASM build. It provisions the
  pinned wasi-sdk because stock Apple clang has no WebAssembly backend; the
  build probes and exports its clang as `CC_wasm32_unknown_unknown` before
  Cargo can reach a C dependency.
- **Parallel worktrees:** never share a `CARGO_TARGET_DIR` across
  concurrently-building worktrees — cargo serves a sibling branch's rlibs and
  the resulting green or red is untrustworthy (#1052). `source
  scripts/dev/agent-build-env.sh` in each worktree; treat any result after an
  ENOSPC as suspect until a clean rebuild. Symptoms and recovery:
  [the KCS note](docs/kcs/kcs-issue-parallel-worktree-builds-serve-stale-artefacts.md).
- **Build environment:** in cloud sessions the session-start hook exports
  `agent-build-env.sh` to every shell: one target per checkout, incremental
  test builds, no debuginfo, and CI's test opt-level 1. Without that
  opt-level the suites run about four times slower and `depth_guard`'s
  stack-budget test overflows, aborting its whole harness. Do not set
  `CARGO_INCREMENTAL`, `CARGO_PROFILE_*`, `RUSTFLAGS` or `CARGO_TARGET_DIR`
  yourself or in a subagent prompt: any difference changes cargo's
  fingerprint and rebuilds the workspace beside the old build. Elsewhere,
  `source scripts/dev/agent-build-env.sh`. It also points `cargo xtask` and
  `cargo xtask-backing` at the test profile, so the gates reuse the units
  `cargo test` built; run a binary the same way, `cargo run --profile test
  -p tcl`, never a plain dev `cargo run`. Check and clippy stay on dev.
  Where `sccache` is installed it also sets `RUSTC_WRAPPER=sccache` with one
  20 GB cache per machine (`~/.cache/sccache`), which shares third-party
  crates across worktrees and changes no unit. `make prune-targets`
  (`DRY_RUN=1` to list) deletes a target's superseded, empty and
  three-day-old unit and incremental directories.
  What one isolated edit costs a worktree under this environment is
  measured by
  `scripts/dev/worktree-cost.py`
  ([design](docs/design/build-time/259-worktree-cost.md)).
- **Parallel agents:** a container builds one workspace at a time (a full
  test build needs ~30 GB and every core). Subagents share their parent's
  machine whatever isolation they ask for, so run them one at a time in one
  checkout. For real parallelism, give each task its own cloud session and
  branch; never let two agents edit or build the same checkout at once.
- **Is it my change?** Several suites carry known failures, so judge a change
  by the failing set, not the exit code: `scripts/dev/failset.py baseline --
  <cargo test args>` on a clean tree, then `failset.py check -- <same args>`
  after editing. Runs are cached by source state, so a committed change's
  check is the next change's baseline.
- **Long commands:** run builds and test suites in the foreground with
  `timeout`, not as a background job watched by a loop polling its log; a
  watcher outlives a killed run and waits forever.
- `make help` lists every target. `make codegen` regenerates every generated
  file (editor catalogues and settings, AI prompts, iRule-test data); the
  `xtask-check` drift gates fail when one is stale, so regenerate and commit
  alongside any diagnostic or optimisation change.

## Invariants

### The registry is the source of truth

Per-command knowledge lives in `tcl-registry` (`CommandSpec` and its
descriptors), never as `match cmd_name { "foo" => … }` in the compiler,
analyser, or LSP — those are generic consumers. When a command needs
behaviour the spec cannot express, **extend `CommandSpec`** — a field, a small
descriptor, or a typed hook ID the consumer dispatches on (`hooks.rs`,
`side_effects`, `taint_*`, `arg_role_resolver`, `definition_body`) — rather
than teaching a consumer about the command by name. The typed lowering,
codegen and inline-codegen hook IDs (`LoweringHookId`, `CodegenHookId`,
`InlineCodegenHookId`), `SemanticOperationId`, `IntrinsicId` and `Arity` are
owned by `tcl-native-model`, below the registry, because the engines read
them too; `tcl-registry` re-exports each at its old path, so a spec and a
consumer name them as before, and a new variant is added in the native model.
Argument roles,
definition-body grammars (TclOO, snit, and itcl are pure data over
`MemberKind` and each member's `MemberEffect`; a new class system is a
`DefinitionBodyGrammar` plus a `DefinerFamily` arm, not walker code, and a
consumer routes a member by `DefinitionBodyGrammar::member_row`'s effect,
never its keyword), taint, side effects, const-fold,
lowering, and codegen all take this shape. Migration debt is tracked, not
grandfathered: a hardcoded name moves into the registry, never multiplies. The
irreducible analyser-local semantics (routing a member to its `ClassDef`
field, whether a body opens a method scope) are documented at their call
sites and are not debt.
[command-registry.md](docs/design/compiler/command-registry.md),
[tcloo-implementation.md](docs/design/contracts/tcloo-implementation.md).

### Command registry

- Commands live in the registry's per-dialect spec packs — except the EDA
  vendor libraries, which ship as bundled `SpecTcl` loadables in
  `specs/*.tclspec` and reach a registry only through `tcl_spectcl::bundled`
  ([spec-packs.md](docs/design/registry/spec-packs.md)). Edit the
  `.tclspec`, not Rust.
- Add a command's `CommandSpec` and its WASM runtime backing in the same
  change (see *WASM command parity*), and declare the spec's
  `runtime_backing` to match: `cargo xtask-backing command-backing` holds a core
  command's declaration to what the runtime reports registering.
- Argument roles resolve `clause_grammar` → `arg_role_resolver` →
  `arg_roles` → `assigns_variable_at`; a clause grammar states where a
  chain's keywords, conditions and scripts sit, and the resolver is
  authoritative for the rest. Compound commands
  (`dict for`, `namespace upvar`) are a base command plus a subcommand word,
  handled by registry `SubCommand` entries, whose roles, clause grammar and
  state transitions the analyser reads generically, and by hook IDs in
  lowering, codegen, and the analyser's short residue; check the
  subcommand's descriptors and hook IDs before hunting for a missing branch.
  A document's own `# tcl-lsp: stub` declarations answer that same query
  nearest-wins through `DocumentCommandSurface`, and travel to lowering and
  the interprocedural scan on `UnitBuildOptions::declared_commands`
  ([dialect-stubs.md](docs/design/contracts/dialect-stubs.md)) — so a role a
  consumer reads from the registry it also reads from a stub.
- Two drift gates in `make xtask-check` keep the spec surface honest:
  `cargo xtask audit-option-dialects --check` (every option the tclsh audit
  probes has an `OptionSpec`; a `KNOWN_UNSPECIFIED` waiver expires when its
  gap closes — #1396) and `cargo xtask callback-inventory --check` (every
  script / command-prefix position sits in exactly one authored tier —
  [callback-surface-inventory.md](docs/design/contracts/callback-surface-inventory.md)).
- Native specs and the SpecTcl DSL keep functional parity: registry field,
  loader spelling, renderer, and studio form move together, or a `GAPS`
  entry says why not
  ([command-spec-studio.md](docs/design/contracts/command-spec-studio.md)
  § *Parity with native specs*).
- A SpecTcl 2.0 pack is evaluated, not walked: write canonical form unless
  repetition is the problem, run `tcl spec export` / `spectcl_expand` and
  read the expansion before shipping, prefer `-available` rows to
  `available?` ([spec-packs.md](docs/design/registry/spec-packs.md)
  § *Authoring rules for SpecTcl 2.0*).

### Shared semantic owners

Names, lists, dicts, numbers, escapes, word spans, indices, option prefixes,
expr, segmentation, comment lines, `when` blocks, dialect facts, the C Tcl
oracles, platform bootstrap, and SslicTcl declarations each have one owner
crate and one semantic axis; never re-derive one, and never add an
owner-shaped implementation without updating the contract and its gate.
`cargo xtask owner-resolution` (in `make rust-check`) enforces it. Owner map:
[shared-utility-contracts-rust.md](docs/design/contracts/shared-utility-contracts-rust.md).
For name representations, lookup context and consumer boundaries, read
[name-handling.md](docs/design/contracts/name-handling.md).
Maintain the [wild-pattern catalogue](experiments/name-handling/patterns/README.md)
when discovering a naming idiom. Record actual Tcl scripts, environments,
questions, assumptions and measured results using the
[Tcl execution evidence standard](docs/design/contracts/tcl-execution-evidence.md).
An unanswered provider or unreached lookup stays explicit. Source reviews,
implementation notes and older proof records are development material, not Tcl
execution evidence.

### WASM command parity

Every command in `tcl-registry` needs backing in `runtime/rust/` — a handler,
a definition in the Tcl library the runtime embeds, or a declaration that
nothing executes it there. The spec says which, in its `runtime_backing`;
the runtimes say what they registered, through `Interp::backing_report`
(`runtime/rust`) and `Vm::backing_report` (`tcl-vm`). `cargo xtask-backing
command-backing --check` (its own package, so `xtask` builds no engine) asks both, holds every core command's declaration
to the WASM runtime's answer, writes
[wasm-command-backing.md](docs/generated/wasm-command-backing.md) from the
two, and fails on a disagreement; a real gap goes on `KNOWN_UNBACKED` in
`rust/xtask-backing/src/command_backing.rs` until it gains a handler, and it is the
only list. The engines read core specs from `tcl-catalogue-core`'s images,
which `command-backing` also reads. Library accelerators (`implementation
-native` rows) are never a command's `runtime_backing`: both runtimes list
them in a separate section of `backing_report`, and `command-backing --check`
fails when the engines disagree on one. A runtime built without libtommath
reports the handlers that need it as needing it, so the gate answers the
same either way. The `wasm_stdlib` feature embeds Tcl scripts and the
Tcl-level `tcltest` package in the runtime VFS; it is not a port of the C
`test*` commands and does not bundle package-driven extensions. Pipeline:
[wasm-codegen.md](docs/design/compiler/wasm-codegen.md); extensions:
[wasm-extensions.md](docs/design/compiler/wasm-extensions.md).

### Word-token closing delimiters

A braced / bracketed / quoted token's `end.offset` is the last *inner*
character and the closer is one past it — except an empty `{}` / `[]` / `""`,
whose `end` sits *on* the closer. Never re-derive the closer as
`end.offset + 1` (#527). Command and word ranges come from the red-green CST
through the segmenter; the IR statement range is the authoritative span —
trust it rather than re-deriving.
[syntax-tree.md](docs/design/compiler/syntax-tree.md).

### Lexer, lowering, LSP

- A stray `}` or `]` is `TokenType::Esc`; check `tok.kind`, not just
  `tok.text` — a `}` typed `Str` is structural.
  [lexing-segmentation.md](docs/design/compiler/lexing-segmentation.md).
- A lowering hook that cannot safely specialise a construct falls through to
  the generic call IR: the compiler only inlines what it can prove is safe,
  the runtime handles the rest, and a helper returning `None` is conservative,
  not incomplete.
  [lowering-dispatch.md](docs/design/compiler/lowering-dispatch.md).
- LSP feature handlers are always registered and check their enable flag in
  the body, so `didChangeConfiguration` toggles them live; diagnostics stay
  push-only and never advertise `diagnosticProvider`.
  [lsp-feature-providers.md](docs/design/contracts/lsp-feature-providers.md).

## Code style

[CONTRIBUTING.md](CONTRIBUTING.md) is the style guide;
[engineering-guide.md](docs/design/rust/engineering-guide.md) is the Rust
one. Non-negotiables: `clippy::pedantic` clean with **no new `#[allow]`**
(fix the cause; the one pass is a config constructor whose parameters *are*
the config); UK spelling in identifiers and comments; plain minimal comments,
no banners; the AGPL header on our own source only — never on vendored code,
generated files, fixtures, or `.github/workflows/*`.

### What tests test

Owner rule, 26 November 2026. Tests test public boundaries, contracts and
truth against an oracle (real `tclsh` 8.4–9.1, `jimsh`, BIG-IP evidence),
not internal implementation detail.

- **Prefer, in order:**
  1. oracle and conformance rows that compare our answer with the real
     interpreter;
  2. contract tests on a crate's public API, or on a documented contract
     (`docs/design/contracts/`);
  3. end-to-end behaviour through the CLI, LSP or MCP.
- **Reported regressions** need a test through a product surface the reporter
  used, such as the LSP server, the CLI or MCP. Add a compiler or crate test
  alongside that test when it pins a separate contract. The held `lsearch -all`
  list in #2583 produced different diagnostics at the internal and product
  entries.
- **Assertions on private state, field layouts or pass internals** are a last
  resort, and only for invariants with no public observation. They stay
  unit tests inside the owning crate, under `#[cfg(test)]`.
- **Moving a test out of a crate:** rewrite it against that crate's public
  API. Don't widen visibility for tests, and don't put test bodies in `src`
  behind a `test-support` feature.
- **A test that breaks on a behaviour-preserving refactor** is testing the
  implementation. Rewrite it against the boundary it should guard.
- **Existing tests are cleaned up too** (owner, 27 November 2026; plan item
  499). A change that edits a test file brings that file's tests into line:
  rewrite private-state assertions against the public API or the oracle, or
  delete them and record what they asserted.

## Documentation

Two kinds: **KCS notes** (`docs/kcs/`, one plain-English answer per question;
six categories and fourteen rules in [STYLE.md](docs/kcs/STYLE.md)) and
**design docs** (`docs/design/`, contracts and internals, jargon allowed, one
contract per file). A feature change ships with its README, KCS, design-doc,
glossary, and screenshot updates in the same PR
([CONTRIBUTING.md](CONTRIBUTING.md) § *Documentation required for a PR*);
`cargo xtask kcs-index-links` fails on an unindexed note or a broken link.

Before merge, remove temporary implementation ledgers, continuation prompts,
state documents and development-process narratives, including their links and
generated copies. This cleanup applies to documentation and all code comments,
including API doc comments, tests, scripts, templates and generated sources.
The audit is repository-wide, including pre-existing material outside the issue
or changed-file set. Remove or correct stale claims, obsolete guidance, abandoned
plans, completed TODOs and development chaff against the current implementation.
Audit process references to phases, lanes and steps in context;
retain terminology that actually describes current runtime/compiler semantics or
user procedures. Shipped documentation describes the current code and its
contracts; minimal comments explain necessary how/why. Preserve reproducible
experiment sources, results, oracle provenance and conformance tests. Development
history belongs in git, not the final PR, documentation or code comments.

## Build and release

- Four layers — Makefile + cargo bins, `scripts/*` helpers, CI, gated
  publishing — and one invariant: **a publish secret lives only as an
  Environment secret on a protected, manually-approved Environment** with a
  `v*`-tag-only policy, never as a plain repo or org secret.
  [release-and-publish.md](docs/design/contracts/release-and-publish.md).
- The tag selects the channel: even-minor `v2.x` is stable, odd-minor is
  pre-release; `scripts/release/prerelease.sh` is the single decider.
  `scripts/release/rust_release.sh` (`next` → `preflight` → `prepare` →
  `tag`) benchmarks the release and regenerates the release-notes graphs;
  never hand-edit the `## Performance` section of `RELEASE_NOTES.md`. The
  `release` skill drives the whole flow.
- **Updating dependencies includes tracked upstreams.** When you update
  dependencies, also check upstream tools we pin by commit and format, such
  as tbcx (`docs/design/compiler/bytecode-image.md`). Bump the pin, rerun its
  fixtures, and re-export the interop units when the Tcl patchlevel pin or the
  tbcx format moves.
- The embedded SslicTcl trust-store data is refreshed only deliberately
  (`make update-source-data`, then `make check-source-data`):
  [sslictcl-source-data.md](docs/design/contracts/sslictcl-source-data.md).
