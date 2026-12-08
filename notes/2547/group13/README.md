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
