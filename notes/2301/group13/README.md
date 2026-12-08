# #2301 — group 13 evidence

Base: origin/rust 0f9271d8. Branch `claude/group13-2301`.

## Current state

`cargo metadata --locked --format-version 1` passes in all 12 directories holding a tracked
`Cargo.lock` (root, editors/zed, runtime/rust, rust/bigip-query-wasm,
rust/bigip-report-gen/{python,wasm}, rust/tcl-{explorer,lsp-server,spec-studio,vm}-wasm,
rust/tcl-lsp-server-wasi, rust/zed-query-check). `--no-deps` does NOT detect a stale lock
(it skips resolution), so the gate uses full locked resolution.

Negative control: deleting the `tcl-pkg-model` package from
`rust/tcl-spec-studio-wasm/Cargo.lock` makes `cargo metadata --locked` exit 101
("cannot update the lock file … because --locked was passed").

Side finding: CI's unconditional `cargo-deny` job (`scripts/dev/cargo-deny-all.sh`,
`cargo deny --locked` per tracked lockfile) already fails on that stale lock
(`cargo-deny-stale.txt`, cargo-deny 0.22.3 rc=1), but nothing local runs it unless cargo-deny is
installed, and it is a supply-chain job, not a named lockfile gate.

## Archived draft review

`patches/2301/{candidate,test-first}.patch` (base 56471ee9): gate over exactly the four
wasm/wasi hosts, a Python fake-cargo test, and a doc paragraph inserted inside step 7's code
example in test-tiers-and-ci-gates.md. Not applied: the maintainer's work fix (74d739f3c5)
checks every tracked lockfile, which also covers runtime/rust, zed, python and future hosts.

## Fix

- `scripts/dev/check-host-lockfiles.sh`: `cargo metadata --locked` beside every
  `git ls-files '*Cargo.lock'`; names each stale or orphan lockfile; checks all before failing.
- `scripts/dev/test-host-lockfiles.sh`: stand-in cargo; every tracked lockfile gets exactly
  one `metadata --locked --format-version 1` call, an untracked one none; a stale one fails by
  name without stopping the rest; a lockfile without Cargo.toml fails by name.
- `make check-host-lockfiles`, prerequisite of `xtask-check` (so of `rust-check`).
- development-environment.md pin table names the gate.

`negative-control-gate.txt`: the gate with the stale studio lock: rc=1, names the file.
