# C139 — tcl-spectcl cache test races unguarded pack loads

Owner: group 1 agent. Worktree `/home/user/wt-c139`, branch from origin/rust a44291bb, `source scripts/dev/agent-build-env.sh` (target `/home/user/wt-c139/target`).

## Reproduction (clean a44291bb)

`cargo test -q -p tcl-spectcl --lib` → `249 passed; 1 failed` — `cache::tests::evaluated_rows_replay_templated_packs_and_respect_trust` panics at cache.rs:1200 `assert!(cache_dir.entries().is_empty())`.
`-- --test-threads=1` → 250 passed. The test alone → 1 passed. So it is a race, not a logic error.

## Cause

Temporary probe printing each stray entry at the assertion: two `.pack` files, the bundled `eda_mentor` and `eda_cadence` packs, written into the test's redirected cache directory.
Second temporary probe in `entry_path` (`#[cfg(test)] if REDIRECT_LOCK.try_lock().is_ok() { eprintln!(thread name) }`, run with `--test-threads=1 --nocapture`) named every test that writes a cache entry without holding `cache::REDIRECT_LOCK`:

- `core_surfaces::tests::jim_namespace_proc_shadows_a_builtin_in_the_binding_realm`
- `discovery::tests::a_host_mount_pack_does_not_displace_the_shipped_loadables`
- seven `loader::reference::tests::*` (through the module's `load_asserting` helper)

`REDIRECT_LOCK`'s doc already requires every pack-loading test to hold it; `bundled`, `pack`, `install` and `hooks` each had a private copy of the same `cache_guard()` helper, and these three modules had none.

## Fix

One `#[cfg(test)] pub(crate) fn cache_guard()` beside `REDIRECT_LOCK` in cache.rs; the four private copies removed; the guard taken in the three unguarded sites. Test-only change.

## After

Same probe: 0 unguarded uses. Five consecutive parallel `cargo test -q -p tcl-spectcl --lib` runs: `250 passed; 0 failed` each.
`cargo test -p tcl-spectcl` (all targets): exit 0 ([suite-after.txt](suite-after.txt)).

## 2026-12-09: merge of rust (a000d432)

`rust` conflicted in `rust/tcl-spectcl/src/bundled.rs` (rust added `ScratchDir`;
this branch moved `cache_guard` into `cache.rs`). Kept rust's `ScratchDir` body
and called `crate::cache::cache_guard()`. `cargo test -p tcl-spectcl` all ok and
`make rust-check` exit 0. CI at a000d432 was cancelled at 12:48Z in a repo-wide
sweep; a coordinator is handling CI, so there is no re-run from here.
