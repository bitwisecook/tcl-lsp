# Item 249: `tcl-model`, part 1 (the result lattices)

**[completed]** 3 December 2026. Started 3 December 2026 from base `71e40812ae` (`origin/work`, item 280 completed). The design is [step 5 of the compiler split](../../../../design/compiler/crate-split/05-tcl-model.md) (§ *249: the result lattices*); the parent is [the crate-split design](../../../../design/compiler/crate-split-design.md).

Done when (plan): `rust/tcl-model` exists with `bounded_set` and the completion lattice, no back-edge row points into them, and their old paths are retired.

## Survey at base

| Source in `tcl-compiler` | Lines | Edges inside the compiler |
|---|---:|---|
| `bounded_set.rs` (`BoundedSet`) | 214 (4 unit tests) | none |
| `completion.rs` (`CompletionCodeLattice`, `CompletionObligations`, `MAX_EXACT_COMPLETION_CODES`) | 318 (5 unit tests) | `bounded_set`; the registry core's completion descriptors; `tcl_core_types::Code` |

Consumers: `types.rs`, `literal_contents.rs` (`BoundedSet`); `semantic_analysis.rs` (`CompletionObligations`); `cfg_builder/flow_facts.rs` (`CompletionCodeLattice`); the root re-export `lib.rs:215`. No crate outside `tcl-compiler` names them.

The nine unit tests use the public API only (test partition `ownership/split-tests-tcl-model-249-277.tsv`); they move inline.

## Work packages

| Package | What | State |
|---|---|---|
| P0 | This survey | done |
| P1 | Create `rust/tcl-model` (deps: `tcl-core-types`, the registry core); move both modules with their tests; rewrite the four consumers; delete the root re-export | done |
| P2 | Ledgers and gates: workspace members, crate roles, `deny.toml` (`crate-layer --write`), layering owners, module-layers rows, retired-api-gate needles, project layout, out-of-workspace lockfiles, test-cleanup rows | done |
| P3 | Close-out: workspace clippy, `make xtask-gates`, plan and design state | done |

## Close-out evidence

- `cargo test -p tcl-model`: 9 pass (4 `bounded_set`, 5 `completion`), unchanged bodies.
- `cargo tree -p tcl-model` names no `tcl-compiler`; `crate-layer` passes with the new hand-kept layer.
- `module-layers.tsv` has no `bounded_set` or `completion` row; `module-back-edges.tsv` had none into them.
- `retired_api_gate` rejects the five old paths (unit test `the_result_lattices_cannot_return_to_the_compiler`).
- Workspace clippy `--all-targets -D warnings` clean; `make xtask-gates` 48 of 50 (`registry-axes`: item 558; `file-sizes`: `tcl-cmd-core/src/clock.rs`; both at base).
- `cargo xtask test-cleanup --check` is not in `xtask-gates` and fails at base (92 modules grew); the two stale `bounded_set` / `completion` rows were removed, as the scan no longer reports them.
