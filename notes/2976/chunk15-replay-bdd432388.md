Fixed by #3509, merged as `bdd432388`. Replayed on a clean build of that merge, in its own worktree and target directory.

Run with Rust 1.100.1. Under 1.101.0 the check's own Cargo fixture fails, in the old build as well as the new one; #3432 fixes that separately.

- **P35:** `smoke-targets check`, debug build, one run each: 28.1 s of CPU time on the merge, 84.8 s for the build before the change. Both accept the same unchanged manifest. A test asserts that each source is parsed once across target contexts.
- **P36:** with a configured Cargo target, ambiguous build-script contexts now fail at once; the retry repeated an identical build. An implicit host build still retries with the resolved host triple. The fixture test covers both cases, and a custom target specification.
- `cargo test -p xtask cargo_smoke`: 6 of 6.

