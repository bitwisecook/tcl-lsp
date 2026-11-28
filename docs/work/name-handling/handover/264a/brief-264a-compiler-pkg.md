# Item 264a: one tcl-compiler work package

First read `/tmp/claude-0/-home-user-tcl-lsp/1185aa13-9700-5c16-a6f1-66cc96ab794e/scratchpad/brief-264a-unit.md`, the shared rules. Then read these:
- The header of `docs/work/name-handling/ownership/registry-test-moves-compiler.tsv`. It has the conventions, the packages and the public observation for each module.
- Your package's rows there.
- The per-test list `docs/work/name-handling/ownership/registry-test-moves-compiler-tests.tsv`. Filter it to your package id.

## Already in place (don't recreate it)
- **The harness.** `rust/tcl-compiler-it/tests/it_K/main.rs` already declares `mod unit_support;` and your `mod unit_pNN;`.
- **Your directory.** You own only `tests/it_K/unit_pNN/`: one file per source test module, each declared in that directory's `mod.rs`. You also own the `src` paths of your package's modules, and nothing else.
- **Shared helpers in `tests/unit_support/`**, so don't add your own:
  - `crate::install_surfaces()`. Call it first in every moved test.
  - `builders.rs`: `registry`, `analyse`, `unit`, `diagnostic_codes`, `logical_completion_unit`.
  - `native_entry.rs` and `provider_fixtures`.
  - If you truly need a new shared helper, put it in a new file `unit_support/pNN_*.rs` that only you own.

## What the pilot (P13) learned
- `use super::*` in a test module also pulls in the parent module's private imports. Moved files need explicit public imports.
- Some test names collide with production function names. Match only `#[test]` functions when you cut tests out of `src`.
- A public observation is not always equivalent to the private one. Run every rewrite and check that it still passes, or that it fails exactly as in the baseline.
- After you move tests, delete any `#[cfg(test)]` helpers left unused in `src`.
- **The retired-api-gate.** If a moved file uses a retired-API spelling, prefer rewriting the test. Otherwise list the new file as an owner beside its `src` original in `rust/xtask/src/retired_api_gate.rs`, and say so in your report.
- Record every rewrite, trim and deletion under plan item 499 in `docs/work/name-handling/plan.md`. Append one block per package.

## Building (the shared tree and lock are the bottleneck)
- Draft as much of the package as you can before you build. Then build and test only your harness:
  ```
  TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo test -p tcl-compiler-it --test it_K -- unit_pNN
  ```
  Also build tcl-compiler's lib tests, filtered to your modules.
- Every agent edits `rust/tcl-compiler/src`. A compile error you leave in `src` breaks every other agent, so never leave `src` uncompilable for long. Check `cargo check -p tcl-compiler --all-targets` before each commit.
- Baseline: `registry-test-moves-compiler-tests.tsv` already carries the baseline failures with the fallback on. Compare by name.
- Commit through a temporary index, with only your paths. The pattern is `GIT_INDEX_FILE=$(mktemp)`, `git read-tree origin/work`, `git add <your paths>`, `git commit-tree`, then push. Or merge and push from a temporary worktree. The shared checkout's `work` branch lags behind, because other agents' uncommitted files block merges there.
- Lower the tcl-compiler row in `registry-test-moves.tsv`, and mark your package done in the compiler TSV. These are shared files, so re-read them just before you commit and change only your own row and package.
- Push after each logical chunk (a module group), not only at the end.

## Report
- Counts before and after.
- How many tests were moved, rewritten and deleted, with the reasons.
- Any gate-owner additions.
- What would not go.
