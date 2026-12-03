# Item 265: dependency hygiene for the surface crates

**[completed]** 3 December 2026. Started 3 December 2026 from base `56418386e5` (`origin/work`, item 264 completed). The design is [step 4 of the registry split](../../../../design/registry/registry-split/04-dependency-hygiene.md).

Done when (plan item 265):

1. `cargo tree -p tcl-compiler -e normal` lists no `tcl-dialect-*` or `tcl-lib-*` crate.
2. The gate rejects a normal dependency from a generic crate on a dialect or library crate, and has a test that does.
3. Its known list names no split crate.

Owner decision for this item: no generic crate keeps a dependency edge of any kind on `tcl-catalogue`, so the known list (`surface-dev-edges.tsv`) starts empty.

## Survey at base

### Edges

From `cargo metadata --no-deps` over the root workspace and `runtime/rust`:

- **No generic crate has any edge to a surface crate or `tcl-catalogue`.** `cargo tree -e normal` for `tcl-compiler`, `tcl-lsp-core`, `tcl-codegen` and `tcl-vm` lists none. Item 264a moved the registry-reading tests into `-it` crates, which take `tcl-catalogue` as a dev-dependency.
- **Normal edges to `tcl-catalogue`:** the entry points `bigip-report-gen-rust`, `bpf-tcl`, `f5-cli`, `tcl-cli`, `tcl-debugger`, `tcl-fuzz`, `tcl-lsp-server`, `tcl-mcp`, `tcl-vm-cli`, `xtask`, `xtask-backing`, `tcl-runtime` (`runtime/rust`), and the test crate `tcl-lsp-server-it`, whose shared harness library installs the shipped set.
- **Dev edges** to `tcl-catalogue` and to single surfaces: only `-it` crates (`tcl-registry-it` takes 21 surfaces directly, `tcl-spectcl-it` 3, `tcl-lsp-core-it` 2, `tcl-spec-studio-it` 1).
- **Surface crates' own edges:** `tcl-registry`, `tcl-native-model` and foundation crates (`tcl-dialect`, `tcl-cmd-core`, `tcl-core-types`, `tcl-regex`, `tcl-runtime-api`, `tcl-syntax`); one surface-to-surface edge, `tcl-dialect-jim` → `tcl-dialect-tcl`; one dev edge, `tcl-dialect-tcl` → `tcl-test-support`.
- **`tcl-bigip-schema`'s dependents:** `tcl-bigip`, `tcl-bigip-query`, `tcl-bigip-query-it` (dev) and `xtask`, all inside the design's rule.
- **Out-of-workspace hosts.** `scripts/dev/cargo-deny-all.sh` audits every tracked `Cargo.lock` workspace: the root, `runtime/rust`, `editors/zed`, `rust/zed-query-check` and eight WASM or Python hosts. Each is its own workspace.

### The gate

- `crate-layer` (`rust/xtask/src/semantic_ownership/layering.rs`, in `make xtask-gates`) reads `deny.toml`'s `[bans] deny` wrappers for seven `PROTECTED` crates and checks every direct edge of the root and `runtime/rust` workspaces against them, whatever its kind. `Dependency` already carries `kind`, but only the foundation-owner rule reads it.
- There is no ledger of crate roles, no known list, and no generated block in `deny.toml`.
- `cargo-deny` is not installed in this container; `make rust-deny` installs 0.20.2 on first use.

### `tcl_registry::testing`

Does not exist. The two surface crates' own tests build a static surface list by hand (`install_test_surface` in `tcl-dialect-tcl` and `tcl-dialect-jim`). The design's macro also reads the Tcl core's image from `rust/tcl-catalogue/images/` and binds missing native IDs to abstaining stubs; neither the images nor `tcl-dialect-tcl` as hooks-only exist yet (item 307).

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | Ledgers: `ownership/crate-roles.tsv` (every crate of every tracked `Cargo.lock` workspace, one role) and `ownership/surface-dev-edges.tsv` (header only) | done: 333 crates in 12 workspaces; 237 surface, 39 generic, 22 test, 20 entry, 11 foundation, one each of core, data, schema and catalogue |
| P2 | The gate: role rules by edge kind, ledger completeness, the known list as a ratchet, `crate-layer --write` generating the `[bans] deny` entries of the core, surface and catalogue crates into a fenced block of `deny.toml`, `PROTECTED` covering them; unit tests per the design's verification list | done: 12 tests; the gate passes on the tree, and fails on a trial `tcl-lib-irules` edge in `tcl-compiler`, as does `cargo deny check bans` |
| P3 | `tcl_registry::testing::install!`, used by the surface crates' own tests in place of their hand-built lists | done |
| P4 | Close-out: workspace clippy, `make xtask-gates`, `-it` failure sets of any crate whose dependencies changed, design and plan state | done; results below |

## Close-out results

- **Done when.** `cargo tree -e normal` lists no `tcl-dialect-*`, `tcl-lib-*` or `tcl-catalogue` crate for `tcl-compiler`, `tcl-lsp-core`, `tcl-codegen`, `tcl-vm` or `tcl-lsp-db`. The gate's tests (`cargo test -p xtask --bin xtask layering`, 12) include `a_normal_edge_from_a_generic_crate_to_a_surface_fails`. `surface-dev-edges.tsv` has no row.
- **Trial edge.** `tcl-lib-irules` added to `tcl-compiler`'s `[dependencies]` fails `cargo xtask crate-layer` ("a generic crate takes a surface only as a dev-dependency") and `cargo deny check bans` ("explicitly banned"); reverted.
- **cargo-deny 0.20.2** `check bans`: passes on the root, `runtime/rust`, `editors/zed` and `rust/zed-query-check`. The eight WASM and Python host workspaces' lockfiles are stale at base, so `--locked` stops cargo-deny there before any check.
- **Workspace clippy** (`cargo clippy --keep-going --workspace --all-targets -- -D warnings`): clean.
- **`make xtask-gates`:** 48 of 50 after adding `tcl-pkg`'s row to `dev-edges.tsv` (module-layers now treats `tcl-registry` as a layer; see the design's state note). Failing, as at base: `registry-axes` (item 558) and `file-sizes` (`rust/tcl-cmd-core/src/clock.rs`).
- **`-it` failure sets.** No crate's dependencies changed: no `Cargo.toml` was edited, and `Cargo.lock` is unchanged. So no `-it` comparison was run. The two surface crates whose test harness changed were run: `tcl-dialect-jim` 10 of 10 pass; `tcl-dialect-tcl` 241 of 242, the failure (`string_::tests::string_value_folds_match_tcl`) also failing with the harness change reverted.

## Risks

- **`deny.toml` size.** One generated entry per surface crate (237) plus the core and the catalogue. The wrappers are each crate's current parents that the ledger allows, so they are short except for `tcl-registry`'s.
- **cargo-deny cannot be run here without installing it.** The generated block keeps the existing entry form, which `make rust-deny` already accepts.
