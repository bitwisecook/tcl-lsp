Fixes #2277

The TclVM test runner set the requested filter on the parent package, but left `argv` and `argc` empty. The upstream `package.test` passes `argv` to `loadIntoChildInterpreter`, so its child ran unfiltered. Seed the runner's Tcl arguments before real library initialization and use the same list to configure the parent. The regression invokes the same runner entry. Match and skip filters retain their order and Tcl list values.

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches | Differential |
| --- | --- | --- | --- | --- | --- |
| #2277 | Yes. The runner selected all 403 cases, reporting 363 passed, 8 skipped and 32 failed. | Tcl 8.6.18 and 9.0.4 each select 16 upstream cases and report zero failures | Yes. The real runner supplies empty `argv` and `argc` 0. | Yes. The Tcl 9.0.4 runner replay reports 16 passed, 387 skipped and 0 failed. | Pass. Tcl 9.0.4 and the runner match stdout, stderr and process status for the exact upstream suite and six fixed fixture invocations. |

- Ran the upstream `package.test` with the original Tcl 8.6.18 and 9.0.4 libraries. The C Tcl 8.6.18 run reports 386 skipped. The runner profile is Tcl 9.0, so its process comparisons use Tcl 9.0.4.
- `cargo test -q -p tcl-vm --test tcltest_load runner_filters_reach_real_child_library -- --exact --test-threads=1` failed before the patch and passed all eight scenarios after it.
- `cargo build -q -p tcl-vm --example run_test` rebuilt the process used for the exact differential.
- `cargo test -q -p tcl-vm` passed all 1,716 tests, including the actual WASM integration tests. `cargo fmt --all`, `cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty`, and `CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr` passed.
- The separate child library fix for #2188 is needed to get the 16 selected package tests to pass. The runner regression establishes argument propagation independently of that library startup defect.

The dependency-sweep lockfile and the merged #2188 child startup fix are in the validated tree. The first pushed revision used that exact tested tree. The review revision changes only the test fixture setup. The newer `rust` editor-index merge does not touch the runner, compiler, runtimes, or reference toolchains.

The regression now clears inherited `TCLTEST_OPTIONS` in the fixture subprocess and uses the manifest-owned Tcl release pin. With `TCLTEST_OPTIONS='-match other*'` on the parent, the focused test failed before isolation because the unfiltered case ran zero tests. It passed all eight scenarios after isolation. The full 1,716-test suite and all seven differential comparisons passed again.
