# Item 264a, unit tests: the shared brief

The repo is `/home/user/tcl-lsp` (`bitwisecook/tcl-lsp`), on branch `work`.
- Read `AGENTS.md` first, especially *What tests test*.
- Then read plan item 264a and its owner decisions in `docs/work/name-handling/plan.md` (search for `264a`), and the ledger `docs/work/name-handling/ownership/registry-test-moves.tsv`.

## The owner's decision
Every `#[cfg(test)]` unit test in `src` that reads the registry leaves its crate. There is no dev-edge exception. For each test:
- **Move it** to the crate's `-it` crate (`rust/<crate>-it`; create one if it doesn't exist, copying the `Cargo.toml` pattern of `rust/tcl-vm-it`). Do this when it already uses only public items, or
- **rewrite it** against the crate's public API (behaviour, contracts, public interfaces, and for Tcl, agreement with the tclsh and jimsh oracles), or
- **delete it**, with a one-line reason under plan item 499 in `plan.md`. Delete only when no public observation exists. If a public observation exists elsewhere already, cite the test that covers it.

Never widen visibility (`pub(crate)` → `pub`, `#[doc(hidden)] pub`, or a `test-support` feature that exposes internals) just for a test. A unit test that never reads the registry stays where it is.

## How
- **Find the set.** Run the crate's lib tests with the fallback off:
  ```
  TCL_REGISTRY_TEST_INSTALL= CARGO_INCREMENTAL=0 cargo test -p <crate> --lib --no-fail-fast
  ```
  The value must be empty, because cargo's `[env]` re-adds the variable after `env -u`. Tests that fail on the poisoned cache mutex count too. Re-run a single test by name to confirm it.
- **Baseline first.** Before changing anything, run the crate's tests with the fallback on and save the failures by name (`scripts/dev/failset.py`). Afterwards, each moved or rewritten test passes or fails as before.
- **In the `-it` crate**, install surfaces through `tcl_registry::install_shipped()` with one helper per test binary, as the existing `-it` crates do. Don't use ctor, linkme or start-up hooks.
- **Wire up** new harnesses in `scripts/dev/rust-test-binary-shards.tsv`, `scripts/dev/rust-tests-package-paths.txt`, the workspace members, and the xtask layer tables, following how the existing `-it` crates appear there.
- **Ledger.** Lower the crate's row in `registry-test-moves.tsv` as you go. Remove the row at zero.

## Checks per push (the owner's rule during the split)
- `cargo fmt --check`
- `cargo check --all-targets -p <crate> -p <crate>-it`
- the crate's lib tests with the fallback off (in-scope count falling), and the moved tests in the `-it` crate.

Don't run workspace clippy or `make xtask-gates` per push. Name the checks you ran in each commit message.

## Rules
- Other agents work in the same tree at the same time, on other crates. Stage only your own paths (`git add <paths>`, never `-A`). Don't touch other crates' files.
- Fetch and merge before you push. Never rebase or force-push. If a push is rejected, fetch, merge and push again.
- Push after each logical chunk (a module or a group of modules), so work is never lost.
- Use `CARGO_INCREMENTAL=0`. If disk runs low, run `python3 scripts/dev/prune-targets.py --keep 1`, but only when no cargo process is running (check with `pgrep cargo`).
- Keep model names out of commits and code.
- Commit trailers:
  ```
  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  Claude-Session: https://claude.ai/code/session_017u5g3KHLMa1sDmDf6Zdxfm
  ```

## Report
For each crate, report:
- the counts before and after;
- how many tests were moved, how many rewritten, and how many deleted, each deletion with its reason;
- anything that would not go, with the reason.
