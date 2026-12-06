# 295: the hub crates

Plan item 295 records the post-split measurements against the design's
budgets. It builds on
[289](289-lsp-core.md), [290](290-lsp-server.md), [293](293-mcp.md) and
[294](294-explorer.md), and on items 266 and 287 (`tcl-compiler-it`). It is
the acceptance record for the [workspace overview](overview.md): each hub is
re-measured when its crates build.

## Problem

The measurements and dependency paths in this section describe the
26 November 2026 pre-split tree.

A hub is a crate that nearly every worktree compiles, whatever it works on.
There are two kinds.

**Top hubs** sit above almost everything and are built because agents run
them. This design covers these five:

| Crate | Why every worktree builds it |
|---|---|
| `tcl-mcp` | `.mcp.json` starts `scripts/tcl-mcp`, which runs `cargo run --quiet --locked -p tcl-mcp` each time a client starts |
| `tcl-cli` | the compiler-explorer skill runs `cargo run -q -p tcl-cli --bin tcl` (`.claude/skills/compiler-explorer/explore.py:103`); and `tcl-mcp` depends on it |
| `tcl-lsp-server` | the lsp-client skill drives a built server (`lsp_client.py:719`); editors run it |
| `tcl-lsp-core` | it is in the cone of all three, of `xtask` (every `cargo xtask` gate), of `tcl-spectcl` until 288, and of `tcl-db`, `tcl-cli-support`, `tcl-spec-studio`, `f5-cli` and `f5-xc` |
| `tcl-compiler-it` | created by item 266; every compiler-split worktree runs its tests (item 287) |

What builds them is the tooling, not the code. Every agent session starts the
MCP server, and the two skills build a binary each:

```mermaid
flowchart LR
  mcpJson[".mcp.json"]
  mcpScript["scripts/tcl-mcp: cargo run -p tcl-mcp"]
  exploreSkill["compiler-explorer skill: cargo run -p tcl-cli --bin tcl"]
  lspSkill["lsp-client skill: a built server"]
  xtaskGates["cargo xtask gates"]
  tclMcp["tcl-mcp"]
  tclCli["tcl-cli"]
  lspServer["tcl-lsp-server"]
  xtask["xtask"]
  lspCore["tcl-lsp-core"]
  mcpJson --> mcpScript --> tclMcp
  exploreSkill --> tclCli
  lspSkill --> lspServer
  xtaskGates --> xtask
  tclMcp --> tclCli
  tclMcp --> lspCore
  tclCli --> lspCore
  lspServer --> lspCore
  xtask --> lspCore
```

**Low hubs** sit below almost everything, so an edit to one rebuilds most of
the workspace. Plan item 295's text names these: `tcl-dialect`,
`tcl-lexer`, `tcl-syntax`, `tcl-core-types` and `tcl-registry`. They are
covered in the last section.

### Measurement

`cargo tree -p X --prefix none | sort -u | wc -l`, the plan's measure, counts
a crate twice when it appears both expanded and as `(*)`, and counts the
`[dev-dependencies]` header lines. The table gives it and the deduplicated
count (`sed 's/ (\*)$//'`, header lines dropped), for all edges and for
normal and build edges only, on 26 November 2026:

| Crate | Plan's measure | Deduplicated, all edges | Deduplicated, normal | Workspace crates (all edges) |
|---|---|---|---|---|
| `tcl-mcp` | 467 | 341 | 341 | 43 |
| `tcl-cli` | 304 | 228 | 227 | 37 |
| `tcl-lsp-server` | 276 | 205 | 202 | 36 |
| `tcl-lsp-core` | 263 | 199 | 134 | 29 |
| `tcl-compiler-it` (not yet created; `tcl-compiler`'s dev cone, which it inherits) | 218 | 159 | — | 29 |
| for reference: `xtask` | 312 | 236 | 236 | 36 |

The workspace has 56 members. `tcl-mcp`'s cone holds 43 of them.

The two measures on `tcl-lsp-core`, all edges:

```sh
$ cargo tree -p tcl-lsp-core --prefix none | sort -u | wc -l
263
$ cargo tree -p tcl-lsp-core --prefix none | sed 's/ (\*)$//' | sort -u | wc -l
199
```

The gap is crates listed twice, once expanded and once elided:

```text
tcl-dialect v0.1.0 (…/rust/tcl-dialect)
tcl-dialect v0.1.0 (…/rust/tcl-dialect) (*)
tcl-registry v0.1.0 (…/rust/tcl-registry)
tcl-registry v0.1.0 (…/rust/tcl-registry) (*)
```

## Design

Each hub stops being one in a different way: by ceasing to exist, by no
longer being depended on, or by its edits rebuilding only itself.

### `tcl-lsp-core`: it ceases to exist

289 replaces it with eleven `tcl-ide-*` crates and two adapters. No consumer
then builds all of them:

| Consumer | Builds today | Builds after |
|---|---|---|
| `xtask` | `tcl-lsp-core` (for `semantic_tokens`, `file_uri`, `source_style`, `source_decode`, profile helpers) | `tcl-ide-tokens`, `tcl-ide-diagnostics`, `tcl-source-store`, `tcl-catalogue` |
| `f5-cli`, `bigip-query-wasm` | `tcl-lsp-core` | `tcl-ide-format`, `tcl-source-store` |
| `f5-xc` | `tcl-lsp-core` | `tcl-ide-diagnostics` |
| `tcl-spec-studio` | `tcl-lsp-core` | `tcl-ide-format`, `tcl-ide-names` |
| `tcl-cli-support` | `tcl-lsp-core` | `tcl-source-store`, `tcl-ide-model` |
| `tcl-mcp` | `tcl-lsp-core` | the ten `tcl-ide-*` crates its 21 modules map to (all but `tcl-ide-tokens`), plus `tcl-catalogue` |

Target: no `tcl-ide-*` crate's normal cone contains `tcl-vm`, `tcl-codegen`,
`tcl-spectcl`, `tcl-bigip`, `tcl-irules`, `tcl-sslictcl` or `salsa`. The
largest, `tcl-ide-edit`, stays below 134 crates (today's `tcl-lsp-core`
normal cone), and an edit to one rank-5 crate rebuilds none of its siblings.

### `tcl-mcp`: it depends on libraries only

293 removes the two CLI edges (projected cone 289). After 289 it names the
feature crates it uses rather than all of `tcl-lsp-core`. Nothing depends on
it, so its edits already rebuild only itself; what changes is how much of
the workspace a worktree compiles just to start the MCP server.

It still links `tcl-spectcl` (and so the VM) for its pack tools and
`tcl-bigip` for its BIG-IP tools. That is the tool's real surface.

Target: deduplicated cone at most 289 after 293, and no binary crate in it.

### `tcl-cli`: nothing depends on it, and the skill needs less of it

After 293 nothing depends on `tcl-cli`. Its cone stays large because the
`tcl` binary is the whole toolchain: 227 crates, including `tcl-codegen`,
`tcl-explorer`, `tcl-spectcl`, `tcl-spec-studio`, `tcl-pkg` and `rusqlite`.
After 289 and 294 it loses `tcl-lsp-core` (replaced by the crates it names:
`diagnostic_policy`, `formatting`, `minify`, `source_decode`,
`document_symbols`, `variable_symbol`, `procedure_symbol`, `graphs`,
`config_ini`, `check_payload`, `source_style`, `vfs`) and the explorer's
spectcl edge, though it keeps `tcl-spectcl` for its own pack verbs.

Target: `tcl-cli` has no reverse dependencies (rank gate rule 6).

The compiler-explorer skill runs `tcl explore`. After 294 the explorer's own
cone holds no loader or VM. Item 317 measured a standalone `tcl-explore`
entry point with only `tcl-explorer` and the shipped `tcl-catalogue` as
dependencies.

#### Standalone explorer decision (item 317)

At `e8360d4a24` after item 294, the locked, native normal and build graphs
contained these numbers of distinct packages, including the root:

| Root | Packages |
|---|---:|
| `tcl-cli` | 509 |
| `tcl-explorer` | 86 |
| `tcl-catalogue` | 288 |
| Temporary `tcl-explore` entry point | 325 |

Use `cargo tree --locked -p <root> -e normal,build --prefix none --format '{p}'`,
strip the ` (*)` repeat markers and count unique lines. The temporary root
was a standalone manifest with only the two path dependencies and a lockfile
seeded from the workspace. Its resolved package identities were all in that
lockfile, apart from the entry point itself. Its dependency set equalled the
union of the explorer and catalogue trees (324 packages).

The candidate was 63.9% of the CLI graph, above the strict half threshold.
The catalogue alone exceeded that threshold. The compiler-explorer skill
continues to use `tcl explore`.

### `tcl-lsp-server`: edits rebuild one handler crate

290 splits it into seven crates. The transport's cone is still the whole LSP
stack, because the server is the product. What changes:

- an edit to a handler rebuilds that crate and the transport, not 70k lines;
- the test features (`truth-table`, `transport-fixtures`) are gone, so
  `cargo build` and `cargo test` share one build of every lower crate;
- `tcl-lsp-commands` alone holds `tcl-explorer`, `tcl-bigip-query` and
  `f5-xc`, so an explorer edit rebuilds the commands crate and the
  transport, not the handlers.

The transport follows [item 290's dependency budget](290-lsp-server.md#verification).
An edit to `navigation/hover.rs`'s successor should rebuild two crates.

**Before:**

```text
edit tcl-lsp-server/src/navigation/hover.rs
rebuilds: tcl-lsp-server (70k production lines)
```

**After:**

```text
edit tcl-lsp-navigation/src/hover.rs
rebuilds: tcl-lsp-navigation, tcl-lsp-server (transport, 2.6k)
```

### `tcl-compiler-it`: it follows its tests

Item 266 creates it with `tcl-compiler`, `tcl-spectcl` and
`tcl-engine-tclvm` (and through them `tcl-vm` and `tcl-codegen`). Item 287
then points it at the split crates its tests name. The rule here:

- A test that names one split crate and needs nothing above it moves into
  that crate's own tests (`cargo test -p tcl-binding`), so a binding worktree
  never builds `tcl-compiler-it`.
- What stays is the tests that need `tcl-spectcl` or an engine. Their cone is
  bounded by those two crates' cones, which this item does not shrink; the
  overview's open question on `tcl-spectcl`'s VM edge (the pack loader runs
  packs in the VM through `tcl-spec-hooks`) is what would.
- Nothing depends on `tcl-compiler-it`, and it has no `[lib]` consumers.

Target: after 287, `rg -l` over `tcl-compiler-it/tests` finds no test that
names only one split crate, and its cone is the union of `tcl-spectcl`'s and
`tcl-engine-tclvm`'s.

### The low hubs

Direct dependents in the root workspace (normal, from `cargo metadata`), and
manifests that name each crate anywhere in the tree:

| Crate | Direct dependents | Dev | Transitive dependents | Manifests naming it |
|---|---|---|---|---|
| `tcl-dialect` | 40 | 2 | 48 | 44 |
| `tcl-lexer` | 34 | 0 | 44 | 39 |
| `tcl-syntax` | 32 | 0 | 41 | 33 |
| `tcl-core-types` | 27 | 1 | 49 | 30 |
| `tcl-registry` | 29 | 2 | 33 | 36 |

These cannot stop being depended on; they are the vocabulary. They stop being
hubs by stopping changing:

- `tcl-registry`: the registry split (items 261–265) moves per-command data
  into surface crates that only entry points take; items 117 and 118 take
  the native algorithms and BIG-IP data out.
- `tcl-dialect`: its `build.rs` generates a table into `OUT_DIR`, and
  `generated_release_facts.rs` is 11k lines (items 299 and 300). Release
  facts that only some consumers read move to the dialect crates of the
  registry split (`tcl-dialect-tcl`, `-jim`, `-f5`); `tcl-dialect` keeps the
  `DialectProfile` and family vocabulary.
- `tcl-lexer`, `tcl-syntax`, `tcl-core-types`: no per-feature data today.
  The rule is that none gains any; the rank gate's role column marks them
  `vocabulary`, and a new module in one needs a reviewed ledger row.

### Decisions

- **Measure deduplicated.** The plan's command overstates every cone by
  30–37%. Both are recorded so the history stays comparable.
- **Hubs by use, not by fan-in.** The top hubs have few or no dependents, but
  agent tooling builds them in every worktree. Their cost is set by the
  tooling (`.mcp.json`, the skills), so each design names the tool too.

### Open questions

- **Should `scripts/tcl-mcp` prefer a prebuilt binary in worktrees?** It
  already supports `--allow-prebuilt`. Settle by the owner: the trade-off is
  a stale MCP server against a full build per worktree.

## Work list

1. Add a `scripts/dev/crate-cones.sh` that prints both measures for every
   crate, and record today's table in item 259's baseline.
2. As 288–294 land, re-run it and record each hub's numbers in the step's
   measurement record.
3. After 293: add the rank gate's rule 6 row checks for `tcl-cli` and
   `f5-cli`.
4. Item 317: the [standalone explorer measurement](#standalone-explorer-decision-item-317)
   keeps the compiler-explorer skill on the CLI.
5. After 287: move single-crate tests out of `tcl-compiler-it`.
6. Once `tcl-spec-images` exists (item 307): record its cone and the time it
   adds before each launch path that builds an image-embedding crate
   (`scripts/tcl-mcp`, the compiler-explorer skill, rust-analyzer, the CI
   release containers, the WASM builds). Under decision D-A its dev cone is
   `tcl-spectcl`'s reader, `tcl-source` and the registry core, with no VM or
   compiler; a regression against that is recorded beside the hub numbers.
   Like every number here it is recorded alongside the steps and never
   blocks one (owner priority, 26 November 2026).

## Verification

The [item 259 measurement](../../work/build-test-cost/current-state.md#hub-dependency-measurement-item-295)
records the low-hub rebuild sets and top-hub cones. The plan requires
measurements, a target for each hub and an existing owner for each gap.
Meeting all of the original projections is a separate outcome.

The low-hub target is zero rechecks outside the native workspace's reverse
normal, build and dev dependency graph. Each vocabulary edit can recheck
its full graph, including the edited package. A change to a command or
library table should leave vocabulary crates fresh. The package ceilings
below use the current graph as the baseline for future growth.

| Low hub | Workspace package ceiling | Ownership of data and vocabulary |
|---|---:|---|
| `tcl-dialect` | 349 | Items 301 and 307 keep environment vocabulary here and put shipped facts with the catalogue. |
| `tcl-lexer` | 342 | Release-selected lexical vocabulary stays here. Item 251 extracted retained source machinery. |
| `tcl-syntax` | 339 | Shared syntax stays here. Item 251 extracted source segmentation and syntax-tree ownership. |
| `tcl-core-types` | 350 | Shared vocabulary stays here. Item 248 extracted higher-level name and identity types to `tcl-names`. |
| `tcl-registry` | 327 | Items 261–265 separated the command surfaces. Items 307 and 641 own remaining shipped data and path-semantics moves. |

| Top hub | Normal/build packages | Packages including dev edges | Target and owner |
|---|---:|---:|---|
| `tcl-mcp` | 548 | 549 | At most 289 normal/build packages and no binary dependencies. The binary boundary passes. Items 307 (catalogue images) and 318 (loader and hook runner separation) own the remaining large contributors. |
| `tcl-cli` | 509 | 511 | Zero reverse dependencies. Met. The compiler-explorer skill's separate launcher decision is item 317. |
| `tcl-lsp-server` | 475 | 479 | Item 290's target is at most 464 native normal dependencies, excluding the root. The matching measurement is 468. Item 647 owns the native budget gap, and item 318 owns the loader's engine edge. |
| `tcl-lsp-core` | 0 | 0 | The package is absent. Met under item 289. |
| `tcl-compiler-it` | 1 | 357 | The target test cone is the union of the programmed SpecTcl and Tcl VM engine cones plus its root (103 packages on this tree). The catalogue contains 238 of the 255 packages outside the two-root union, which also excludes the test root. Item 307 owns the catalogue's data-to-image conversion. |

Locked workspace metadata reports no manifest edge to `tcl-cli`, `f5-cli`,
or `tcl-mcp` in any dependency kind. The two launch roots together resolve
557 distinct normal/build packages. The original 569 figure was the sum of
two separate cones, and this run did not time both launches from a cold
worktree.

## Risks

- **Moving targets.** Other agents' work adds dependencies while the split
  runs. The rank gate stops new upward edges; it does not stop cones from
  growing sideways. Re-measure at each step.
- **Tooling drift.** If a skill starts calling a heavier binary, the hub
  returns. The skills' launch commands are listed in this document so the
  check is one `rg`.

## Corrections to the overview

- Plan item 295's text and CSD's table name only the low hubs. The
  costliest hubs for parallel worktrees are the top ones above, which agent
  tooling builds in every worktree. The plan item should cover both kinds.
- The plan's dependent counts (43, 37, 33, 30, 34) match counting manifests
  across the whole tree (44, 39, 33, 30, 36 today) rather than root-workspace
  dependents (40, 34, 32, 27, 29). The text should say which.

## Review fixes (26 November 2026, deep review)

- **C3 (workspace side):** the work list re-measures the image generator
  `tcl-spec-images`, which runs before every image-embedding build, beside
  the hubs. It is recorded, not gated.
