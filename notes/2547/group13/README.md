# #2547 / #2302: group 13 scoping (rust line)

- #2302 was closed as fixed on `work` (e6cd02dbe2: in the tcl-spectcl test build, fall back to a
  per-process temporary directory). That fallback is what #2547 then reported leaking
  (`tcl-spectcl-cache-test-<pid>`). Neither change is on `rust`. There, `cache::dir()` falls back
  to `tcl_userdirs::cache_dir()/spectcl` in every build. So on `rust` an unredirected
  tcl-spectcl unit test writes the developer's cache (#2302's race), and no temporary directory
  leaks (#2547's first symptom is absent on rust).
- Dependent processes: one `tcl diag` of a one-line file writes 7.2 MB of compiled packs under
  `$XDG_CACHE_HOME/tcl-lsp/spectcl` (`cli-writes-user-cache.txt`). So every CLI test that spawns
  `tcl` without pinning `XDG_CACHE_HOME` writes the developer's cache. Some suites pin it already:
  the LSP e2e common harness, pkg_verbs, pkg_build, spec_verbs, the tcl-mcp default_dialect test
  and tcl-vm-cli. Most of `tcl-cli/tests/cli.rs` does not.
- The archived draft (`../unit-cache-ownership.patch`, `../test-first.patch`) fixes only the
  tcl-spectcl unit-test build.
- Plan: in the unit-test build the disk tier is off unless a test redirects it (the draft). Cargo's
  `[env]` points every cargo-launched process at a checkout-local cache directory
  (`TCL_LSP_SPEC_CACHE_DIR`, relative to the checkout); an explicit setting still wins. Proofs:
  - a child-process unit test with an owned TMPDIR and XDG_CACHE_HOME;
  - a CLI test that a spawned `tcl` under `cargo test` leaves an empty XDG cache.

## In-process race: an unlocked pack load writes into a redirected test's cache (found 2026-12-08)

`cargo test -p tcl-spectcl --lib` (threads, one process) fails
`cache::tests::evaluated_rows_replay_templated_packs_and_respect_trust` at cache.rs:1200
(`assert!(cache_dir.entries().is_empty())`) on unmodified rust ad097fb3 in 2 of 3 runs
(`race/lib-rust-reruns.txt`, `race/lib-rust-2.log`), and 6 of 6 on the #2303 branch, whose two extra
discovery tests only shift timing (`race/lib-reruns.txt`). The test passes alone. CI runs nextest, a
process per test, so CI never sees it.

Cause: `redirect_for_test` sets a process-global override. While a cache test holds `REDIRECT_LOCK`
and points the cache at its private directory, a test on another thread that loads a pack without
the lock writes its `.pack` entry into that directory. Unlocked loaders in test code on rust:
`discovery.rs` `a_host_mount_pack_does_not_displace_the_shipped_loadables`
(`bundled::load_discovered_in`), `core_surfaces.rs` `jim_namespace_proc_shadows_a_builtin_in_the_binding_realm`
(`bundled::packs()`), and possibly others reaching the loader indirectly.

Plan (with #2547/#2302): make the unit-test redirect belong to the thread that set it, so the default
off cache of #2547 holds on every other thread and no unlocked test can write into another's
directory. The cross-crate `redirect_for_test` (LSP e2e) stays process-global.

## Green (139f1259, 2026-12-08)

`green/`. The three new tests pass. `cargo test -p tcl-spectcl` passed three times, each with its own `XDG_CACHE_HOME` and `TMPDIR`: 485 passed, 0 failed, 1 ignored. There was no race failure, no `tcl-spectcl-cache-test-*` or `tcl-spectcl-bundled-*` directory, and no `tcl-lsp/spectcl` cache. `cargo test -p tcl-cli` passed: 349 passed, 0 failed.

## Separate findings (not #2547's scope; not fixed here)

- `tcl-cache` writes its 32-byte per-user HMAC key to `$XDG_CACHE_HOME/tcl-lsp/executable-index-key` on first use, including under `cargo test -p tcl-spectcl`. The key is a per-user secret meant to be shared, so this is benign. It is the only user-cache write left in the suite.
- About 64 integration-test fixture directories are left in `TMPDIR` per `cargo test -p tcl-spectcl` run. These are `tcl-spectcl-codegen-*` (39), `-i6-*` (10), `-pack-*` (6), `-workspace-*` (4), `-hooks-*` (3) and `-discovery-*` (2). Small, but they add up the way #2547's cache directories did.
