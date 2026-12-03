# Step 4: dependency hygiene for the surface crates

Part of [splitting tcl-registry](../registry-split-design.md). Plan item 265,
step 4 of item 261. Builds on [step 3](03-extract-crates.md) (item 264), which
creates the surface crates and `tcl-catalogue`. The gate is the registry
split's equivalent of the compiler split's `module-layers` dev-dependency
check (item 247), and shares its known-list form.

## Problem

Step 3 makes the cut, and nothing keeps it.

- **A normal edge brings the whole cascade back.** One `tcl-lib-irules` line
  in `tcl-compiler`'s `[dependencies]` returns every iRules spec edit to the
  compiler's cone, and no gate would notice.
- **The existing gate cannot express the rule.** The `crate-layer` gate
  (`rust/xtask/src/semantic_ownership/layering.rs`) reads `deny.toml`'s
  `[bans] deny` wrappers for four protected crates (`PROTECTED`, line 26:
  `tcl-compiler`, `tcl-codegen`, `tcl-lsp-core`, `tcl-lsp-db`).
  - It checks every direct edge in `cargo metadata --no-deps`, whatever its
    kind. Its `Dependency` struct (line 52) has no `kind` field.
  - cargo-deny 0.20.2 (pinned in the `Makefile`, `rust-deny`) counts dev edges
    too: `deny.toml` does not set `[graph] exclude-dev`.
  - So today a wrapper list is the union of normal and dev parents. The
    `tcl-codegen` entry lists `tcl-vm`, whose edge is a dev-dependency (item
    272).
- **The rule for surfaces turns on edge kind.** A generic crate may take a
  surface as a dev-dependency for its tests, but never as a normal one. Neither
  tool can check that today.
- **Nothing says which surfaces a test should take.** Generic crates' tests
  exercise many surfaces. Counted coarsely over test files on 26 November 2026,
  by files that name a non-Tcl environment or layer:

  | Crate | iRules | iApps / tmsh | Tk | Expect | BPF | Jim |
  |---|---|---|---|---|---|---|
  | `tcl-compiler` | 135 | 15 | 16 | 6 | 3 | 104 |
  | `tcl-lsp-core` | 47 | 9 | 9 | 6 | 1 | 41 |
  | `tcl-vm` | 5 | 0 | 1 | 0 | 1 | 97 |
  | `tcl-lsp-db` | 9 | 3 | 0 | 1 | 1 | 9 |
  | `tcl-codegen` | 4 | 0 | 0 | 0 | 0 | 10 |

  In `tcl-compiler`, 94 of those files are `src` test modules and 44 are under
  `tests/`.

Cargo compiles every dev-dependency into every test target of a package,
`--lib` included, and fingerprints the target on all of them. So a
dev-dependency on `tcl-lib-irules` makes an iRules spec edit recompile
`tcl-compiler`'s whole `--lib` test target. That target is the compiler
itself, built with `cfg(test)`.

## Design

### Crate roles

One ledger, `docs/work/name-handling/ownership/crate-roles.tsv`, with columns
`crate` and `role`, gives each workspace crate (and each crate in
`runtime/rust` and the out-of-workspace WASM hosts) one role:

| Role | Members | May depend normally on a surface crate | May depend on `tcl-catalogue` |
|---|---|---|---|
| `core` | `tcl-registry` | no | no |
| `surface` | `tcl-dialect-*`, `tcl-lib-*` | the surfaces its own rows borrow from (`tcl-dialect-jim` → `tcl-dialect-tcl`) | no |
| `catalogue` | `tcl-catalogue` | every surface | — |
| `data` | `tcl-native-model` ([item 117](117-native-model.md)) | no; it may depend only on foundation crates, and any crate may depend on it | no |
| `schema` | `tcl-bigip-schema` ([item 118](118-bigip-schema.md), 171k lines) | no; it may depend only on foundation crates, and its only dependents are `tcl-bigip`, `tcl-bigip-*` and `xtask` | no |
| `entry` | the binaries and WASM hosts in [step 1's table](01-surface-input.md#entry-points), `xtask` | through the catalogue | yes |
| `test` | `tcl-compiler-it` and the other test-only crates of items 266 and 269–272 | as dev-dependencies | as a dev-dependency |
| `generic` | every other crate that reaches `tcl-registry` | dev-dependencies only | no |

The allowed edges between roles. A dashed edge is a dev-dependency:

```mermaid
flowchart TB
  entry["entry: binaries, WASM hosts, xtask"] --> catalogue["catalogue: tcl-catalogue"]
  catalogue --> surface["surface: tcl-dialect-*, tcl-lib-*"]
  surface --> core["core: tcl-registry"]
  surface --> data["data: tcl-native-model"]
  core --> data
  bigip["tcl-bigip, tcl-bigip-*, xtask"] --> schema["schema: tcl-bigip-schema"]
  schema --> foundation
  generic["generic: tcl-compiler and the rest"] --> core
  generic -.-> surface
  generic -. "known list only" .-> catalogue
  test["test: tcl-compiler-it and the other test crates"] -.-> catalogue
  core --> foundation["foundation crates"]
  data --> foundation
```

Two crates sit near the line, and both are `generic`:

- `tcl-spec-studio` lists the shipped surfaces, but `tcl-cli-support` and
  `tcl-mcp` link it as a library. It reads the installed set at run time
  (step 1), so it needs no edge.
- `tcl-spectcl` resolves `-native ID` through `SurfaceSet::native_hook`
  (step 2), not through a crate edge.

### The gate

The `crate-layer` gate becomes kind-aware and reads the ledger:

```rust
struct Dependency { name: String, kind: Option<String> } // None = normal, "dev", "build"

enum Verdict { Allowed, Violation(&'static str), Known }

fn surface_edge(from: Role, to: Role, kind: EdgeKind) -> Verdict;
```

- **Rules.**
  - A normal or build edge from a `generic` or `core` crate to a `surface`
    or `catalogue` crate is a violation.
  - A dev edge from a `generic` crate to a surface is allowed. To the
    catalogue it is allowed only while the edge is on the known list below.
  - An edge to the `schema` crate from any crate but `tcl-bigip`,
    `tcl-bigip-*` and `xtask` is a violation, whatever its kind. The schema is
    171k lines, and an edge from the core would put it under every crate.
  - An edge from a `surface` crate to any crate outside the core, the
    `data` crates, the foundation crates and the surfaces it borrows from is a
    violation. This keeps surface crates leaves, so a dev edge to one can never
    form a cycle or a cascade. The foundation crates are the ones below the
    core: `tcl-dialect`, `tcl-lexer`, `tcl-syntax`, `tcl-core-types`,
    `tcl-numeric`, `tcl-cmd-core`, `tcl-runtime-api`, `tcl-regex` and their own
    dependencies.
- **Worked verdicts.** Some edges and what the gate says about each:

  | From (role) | To (role) | Kind | Verdict |
  |---|---|---|---|
  | `tcl-compiler` (generic) | `tcl-lib-irules` (surface) | normal | violation |
  | `tcl-compiler` (generic) | `tcl-dialect-tcl` (surface) | dev | allowed |
  | `tcl-compiler` (generic) | `tcl-catalogue` (catalogue) | dev | known: a row in `surface-dev-edges.tsv` |
  | `tcl-codegen` (generic) | `tcl-catalogue` (catalogue) | dev | violation: not on the known list |
  | `tcl-dialect-jim` (surface) | `tcl-dialect-tcl` (surface) | normal | allowed: it borrows Tcl's rows |
  | `tcl-lib-irules` (surface) | `tcl-compiler` (generic) | normal | violation: surfaces stay leaves |
  | `tcl-registry` (core) | `tcl-lib-tk` (surface) | build | violation |
  | `tcl-registry` (core) | `tcl-bigip-schema` (schema) | normal | violation |
  | `tcl-lsp-core` (generic) | `tcl-bigip-schema` (schema) | normal | violation: it reads the schema through `tcl-bigip` |
  | `tcl-cli` (entry) | `tcl-catalogue` (catalogue) | normal | allowed |
- **`deny.toml` is generated, not hand-kept.**
  `cargo xtask crate-layer --write` emits one `[bans] deny` entry per surface
  crate and for `tcl-catalogue`, with `wrappers` set to every crate the
  ledger allows: normal and dev parents together, because that is what
  cargo-deny can check. The generated block is fenced by marker comments.
  `cargo xtask crate-layer` fails when it differs from the ledger, the way
  the other `--check` gates do.
- **Two layers, one source.** cargo-deny then catches any edge from a crate
  outside the wrapper list, for example from an external audit run. The
  xtask gate adds the one thing cargo-deny cannot see, the edge kind. Both
  read the same ledger, so they cannot disagree.
- **`PROTECTED` grows.** It takes every `core`, `surface` and `catalogue`
  crate, and its "needs cargo-deny wrappers" check covers them.

### How generic crates choose their test surfaces

1. **The default is `tcl-dialect-tcl`.** A generic crate's
   `[dev-dependencies]` name `tcl-dialect-tcl`, and its harnesses install it
   with `tcl_registry::testing::install!(&tcl_dialect_tcl::SURFACE)`.
   - `tcl_registry::testing` is an unconditional module of the core, not a
     `test-support` feature: a feature enabled from dev-dependencies gives
     every crate above the core a second build in one worktree (item 296,
     option 2). Nothing here needs `tcl-catalogue`, so the `tcl-codegen` →
     `tcl-catalogue` verdict above stays a violation.
   - `tcl-dialect-tcl` holds hooks only (307, decision 1). The macro reads
     the Tcl core's image from `rust/tcl-catalogue/images/` at run time,
     which cargo does not fingerprint, so a fact edit recompiles no generic
     test target. It binds native IDs the test binary lacks to abstaining
     stubs and prints each stub once.
2. **A test that exercises another surface lives in the crate's test crate.**
   That is `tcl-compiler-it` (item 266), or the test crates items 269–272
   create for `tcl-registry`, `tcl-lsp-core`, `tcl-lsp-db` and `tcl-vm`. The
   test crate takes `tcl-catalogue` and installs the full set. An iRules spec
   edit then rebuilds that small test binary, not the generic crate's own
   test target.
3. **A dev edge to one more surface is allowed** where a crate's tests are
   mostly about it and moving them would split one subject in two. Jim is the
   case: 97 of `tcl-vm`'s test files name it. That crate then pays the
   recompile on that surface's edits, and the ledger records the choice.
4. **Known list.** Today's tests do not follow rule 2. Until they move, a
   crate whose `src` tests need the full set takes `tcl-catalogue` as a
   dev-dependency, as a row in `docs/work/name-handling/ownership/surface-dev-edges.tsv`
   (columns `crate`, `surface`, `reason`). The list may only shrink. A new row
   fails the gate. The first rows are `tcl-compiler`, `tcl-lsp-core` and
   `tcl-lsp-db`, which the table above shows using four or more surfaces.
   **Split crates inherit no known-list row.** When item 90 splits a crate
   out of one of these, the `src` tests that name a surface move to the
   matching `-it` crate in the same step. Otherwise `tcl-binding` and
   `tcl-analysis` would take the catalogue, which links every `tcl-lib-*`,
   and a hook fix in any library would recompile their `--lib` test targets.
5. **The surface crates' own tests** take only `tcl_registry::testing` and
   the surfaces they borrow from. A spec's behaviour under the analyser is
   tested in `tcl-compiler-it`, which already takes everything.

## Decisions

1. **Kind-aware in xtask, kind-blind in cargo-deny.** cargo-deny's `wrappers`
   apply to every edge kind, and `exclude-dev = true` would drop dev-only
   crates from the advisory and licence audit too. The kind check belongs to
   the gate that already runs first.
2. **A ledger, not a naming rule.** Treating `tcl-lib-*` as surface by prefix
   would work for the crates step 3 creates, but not for `tcl-catalogue` or
   the test crates, and it would let a misnamed crate through. The ledger also
   feeds item 247's crate order.
3. **Rule 2 over a lighter dev-dependency.** A smaller surface set on the
   generic crate's own target cuts the recompile it pays. Only moving the test
   out removes it, because Cargo cannot scope a dev-dependency to one target.
4. **An unconditional testing module, not a feature** (item 296, option 2).
   The gate, not the compiler, keeps it out of production use.

## Open questions

1. How many of `tcl-compiler`'s 94 `src` test files that name a non-Tcl
   surface can move to `tcl-compiler-it` without widening internals? Settled
   by item 267's visibility count for those files. Each moved file shrinks the
   known list's reason, and the row goes when the count reaches zero.
2. Does `tcl-vm` keep a dev edge to `tcl-dialect-jim`, or move its Jim tests
   out? Settled by item 259's script: the recompile time of `tcl-vm`'s test
   target after a Jim spec edit, against its share of edits that touch Jim.

## Work list

1. Seed `crate-roles.tsv` from `cargo metadata`, and review the `generic`
   and `entry` rows by hand.
2. Add `kind` to `layering.rs`'s `Dependency`, the role rules, the known list
   and `--write`. Extend `PROTECTED`.
3. Generate the surface and catalogue `[bans] deny` entries into `deny.toml`.
   Check that `make rust-deny` and `cargo xtask crate-layer` pass on the tree.
4. Set each generic crate's `[dev-dependencies]` per the rules above, and
   seed `surface-dev-edges.tsv` with the edges that remain.
5. Add the harness install lines step 3's macro needs, one per harness.

## Verification

- **Unit tests** in `layering.rs`:
  - a normal edge from a generic crate to a surface fails;
  - a dev edge passes;
  - a dev edge to the catalogue fails unless listed;
  - a surface crate with an edge to a generic crate fails;
  - a stale generated `deny.toml` block fails.
- **Done when:**
  - `cargo tree -p tcl-compiler -e normal`, and the same for each crate item
    90 splits out, lists no `tcl-dialect-*`, `tcl-lib-*` or `tcl-catalogue`;
  - so do `tcl-lsp-core`, `tcl-codegen`, `tcl-vm` and `tcl-runtime`;
  - `make rust-deny` passes;
  - the gate passes with the seeded known list.
- **Measured** with item 259's script:

  | Edit | What to record |
  |---|---|
  | one `tcl-compiler` source file | crates rebuilt by `cargo test -p tcl-compiler --lib --no-run`; no surface crate may be among them |
  | one iRules spec | crates rebuilt by the same command; with `tcl-compiler` on the known list its test target recompiles, and the figure is the cost the list's removal will save |
  | one iRules spec | crates rebuilt by `cargo test -p tcl-compiler-it --no-run` |
  | one Tcl core `.tclspec` row (after 307) | crates rebuilt by `cargo test -p tcl-compiler --lib --no-run`: none; by `cargo build --workspace --all-targets`: `tcl-catalogue`, the binaries, the WASM hosts, `xtask` and the `-it` crates |

## Risks

- **A surface crate grows a generic dependency.** For example, a hook in
  `tcl-lib-irules` reaching for a compiler type. The surface-leaf rule fails
  it at once. The fix is a core type or a hook signature, never the edge.
- **The known list stops shrinking.** The rows name their reason, and item
  287 (the test crate's own dependencies) revisits them once the compiler
  split's crates exist.
- **A harness that installs too little.** It fails at its first registry read,
  with step 1's message. Nothing silently serves an empty table.

## Review fixes (26 November 2026)

- **R2:** rule 1's macro is `tcl_registry::testing::install!`, which needs no catalogue edge; rule 4: split crates inherit no known-list row.
- **R6:** rule 1, rule 5 and decision 4: an unconditional `tcl_registry::testing` module, not a `test-support` feature.
- **R7:** the `schema` role, its rule, its verdict rows and the diagram: no core or generic edge to `tcl-bigip-schema`.
- **R12, R14:** lines 146–148 no longer assume Tcl facts in `tcl-dialect-tcl`; the measured table gains the `.tclspec` edit with `xtask` named.

## Note: test homes (1 December 2026)

Recorded in [the split-test decisions](../../../work/name-handling/ownership/split-tests/decisions.md), section 3. These rules refine *How generic crates choose their test surfaces*:

- A test lives with the crate whose public contract its assertions check, in that crate's `-it` crate when any surface must be installed.
- A test crate installs the surfaces the assertion names and takes the catalogue only for shipped-set subjects or an unproved closure.
- Shipped-set tests live in `tcl-catalogue`'s own `tests/`; no `tcl-catalogue-it` is created.
- A test that also needs `tcl-spectcl` goes to `tcl-spectcl-it`.

## State, 3 December 2026: built

Plan item 265 built the gate in `rust/xtask/src/semantic_ownership/layering/roles.rs`, called by `cargo xtask crate-layer` (in `make xtask-gates`). The ledger is [`crate-roles.tsv`](../../../work/name-handling/ownership/crate-roles.tsv), the known list [`surface-dev-edges.tsv`](../../../work/name-handling/ownership/surface-dev-edges.tsv), and the macro `tcl_registry::testing::install!`. Where the build differs from the text above:

- **No known-list rows.** Owner decision, 3 December 2026: no generic crate keeps an edge of any kind on `tcl-catalogue`. Item 264a had already moved the tests that read the shipped set into `-it` crates, so `tcl-compiler`, `tcl-lsp-core` and `tcl-lsp-db` take neither the catalogue nor any surface, and the list is empty. The ratchet still works as rule 4 says: an unlisted dev edge to the catalogue fails, and so does a row whose edge is gone.
- **A `foundation` role.** The ledger names the foundation crates (the eight above and their own dependencies: `tcl-expr`, `tcl-platform`, `tcl-value-syntax`) with a role of their own. A foundation, data or schema crate's normal and build edges may reach only foundation crates. `generic` also covers the crates that do not reach `tcl-registry`, such as the Zed extension.
- **Every audited workspace.** The gate reads every workspace with a tracked `Cargo.lock`, the set `make rust-deny` audits, not only the root and `runtime/rust`. The ledger has a row for each of their crates, and fails on a crate with no row or a row with no crate.
- **Cones, not only edges.** A generic or core crate also fails on a normal or build edge to any crate whose normal cone holds a surface or the catalogue, such as an entry point or a test crate's harness library. This holds the done-when's `cargo tree -e normal` form, which a direct-edge rule alone would miss.
- **The surface-leaf rule reads normal and build edges.** A surface crate's dev-dependencies (`tcl-dialect-tcl` → `tcl-test-support`) never reach the crates above it, so they cannot form the cascade the rule prevents.
- **The generated wrappers are the allowed parents that exist.** Each core, surface and catalogue crate's entry lists the crates that depend on it today with an edge the rules allow, not every crate that could. A new allowed edge then needs `cargo xtask crate-layer --write`, which the gate's stale-block check asks for. The block also covers `tcl-registry`, since `PROTECTED` takes the core. The block sits inside `deny`'s array, between `# BEGIN crate-layer` and `# END crate-layer` comments.
- **The macro installs only what it is given.** `tcl_registry::testing::install!(&tcl_dialect_tcl::SURFACE)` installs the listed surfaces from a static list. Reading the Tcl core's image from `rust/tcl-catalogue/images/` and binding missing native IDs to abstaining stubs wait for item 307, which creates those images and makes `tcl-dialect-tcl` hooks-only. No generic crate's own tests install a surface today, so work list step 5 has no harness to change; the surface crates' own tests (rule 5) use the macro.
- **`tcl-runtime` is an entry point**, as [step 1's table](01-surface-input.md#entry-points) says, and its normal tree still lists `tcl-catalogue`. It moves to `tcl-catalogue-core` when [item 307](../model/307-libraries-as-data.md) creates that crate; until then the done-when's `tcl-runtime` clause does not hold, and the gate allows the edge.
- **Test crates may take the catalogue normally.** `tcl-lsp-server-it`'s harness library installs the shipped set, so its edge is a normal one. Nothing depends on a test crate, and the cone rule fails any generic crate that would.
- **`module-layers` sees the new layers.** Item 247's gate reads every `deny.toml` entry with wrappers as a layer, so it now also reports dev edges that reach the core from below it: `tcl-pkg`'s drift test (`tests/manifest_env_drift.rs`) takes `tcl-registry` as a dev-dependency, and is a row of `dev-edges.tsv`.
- **Checked with cargo-deny 0.20.2:** `cargo deny check bans` passes on the root, `runtime/rust`, `editors/zed` and `rust/zed-query-check` workspaces, and rejects a trial `tcl-lib-irules` edge in `tcl-compiler`'s `[dependencies]`, as `crate-layer` does. The eight WASM and Python host workspaces' lockfiles are stale at base (`--locked` refuses them), so cargo-deny does not reach them; `crate-layer` reads them with `cargo metadata --no-deps`.
