# Chunk 07 validation: PR #3182 (rust de0b719b, parent 4409034e)

Verdict: PARTIAL (all checks that ran passed; full suite and the revert step were not completed because disk fell below the 10G floor).

## 1. Build / invocation
- The standalone runtime has no CLI binary. CI parity is the cargo test `runtime/rust/tests/tclsh_parity.rs`
  (runs every vector in rust/tcl-vm/tests/data/tclsh_parity, 8.4-9.1, file + stdin, via Interp) inside
  `make runtime-rust-test` (= `cargo test --locked --features engine` with TCL_TOMMATH_DIR) and
  `make runtime-rust-test-no-tommath` (`cargo test --locked`, libtommath absent).
- The dev runner is `examples/run_script` (`--quiet --tcl-version X.Y script|stdin`).
- Built: `cd /home/user/rc5/runtime/rust; TCL_TOMMATH_DIR=/home/user/tcl-lsp/tmp/tcl9.0.5/libtommath
  CARGO_TARGET_DIR=/home/user/rc5/target cargo build --locked --features engine --examples`
  (rc5 had no tmp/ libtommath; I read the 9.0.5 tree from the tcl-lsp checkout, read-only).

## 2. variable_reference_words vector
run_script on the .tcl as file and on stdin for 8.4, 8.5, 8.6, 9.0, 9.1, compared to the .expect section and to
~/.local/bin/tclsh<ver>: all 10 runtime outputs byte-identical to .expect and to live tclsh (tclsh also == .expect).
Line 13 on 8.4 prints `1 1 1`.

## 3. Tests (with libtommath)
- Full `cargo test --locked --features engine`: lib unit tests aborted at
  `interp::tests::missing_alias_unknown_cycle_is_bounded` with a native stack overflow (debug build, default 2 MiB
  test thread stack). Test and code are untouched by the PR. With `RUST_MIN_STACK=67108864` the same binary
  passes: lib 786 passed, 0 failed. Not checked on parent 4409034e (no rebuild, disk) so whether it is Older is unverified;
  CI passed per the PR text, so likely a local toolchain/stack difference.
- tclsh_parity: 1 passed (all vectors, all versions, both entries).
- trace_semantics: 50 passed, 0 failed, including the new
  `braced_array_reads_use_the_literal_element_for_lookup_and_traces`.
- NOT run: the other ~27 integration test binaries and the no-tommath config (building them would have taken disk
  below 10G; it was 9.4G free after the lib build). The PR body's 1,064 / 872 counts are therefore not independently reproduced.

## 4. Revert check
Skipped: disk was already 9.4G (< 10G floor) and the revert needs rebuilding lib + two test binaries (~160 MB each).
The change is small (one `substitution_target` helper used at 4 sites), so it would otherwise be feasible. No source was modified;
`git status --short` is clean.

## 5. Extra shapes
53 snippets (/tmp/claude-0/w/sh/s*.tcl) x 5 versions, runtime vs tclsh. Covers `${a(k)}`, `${a}(k)`, `$a\(k)`,
`${a(k k)}`, `${::a(k)}`, `[set ${n}(k) 1]`, subst, eval, upvar, global/variable, array set, unset, info exists,
read/write traces, expr, incr/lappend, `${a($k)}` (literal), `${a(k,$i)}`, `${a()}`, `${a(k\))}`, unbalanced `${a(k}`.
Output compared with run_script's `error: ` prefix / tclsh errorInfo tail stripped (uncaught-error formatting differs by harness, not a bug).
Only one mismatch, all versions:
  `set a 5; array set a {k 1}`  -> tclsh: `can't set "a(k)": variable isn't array`; runtime: `can't set "a": variable isn't array`.
  Class: Older (the `array set` error text; not in PR diff; not verified on parent).
Everything else matched on all five versions (8.4 lacks apply/string cat on both sides, same messages).

## 6. Steward follow-up on 20 December

The independent replay used a clean detached `fdeecbe762a4981629f829de5ce46744e757602c`, which includes #3182. The standalone `run_script` example with libtommath had SHA-256 `8b451a05f66a04896d18778091c61e19ba9df100b87e335d08970ae252e81e9b`. It matched stdout, stderr and exit status in all 30 comparisons against the archived expectations and the live Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 oracles. Each oracle ran the braced reference, read trace and shared `variable_reference_words` parity fixtures by file and stdin. The focused `braced_array_reads_use_the_literal_element_for_lookup_and_traces` test passed.

The replay compares the archived `runtime-braced-ref.tcl` and `runtime-braced-trace.tcl` fixtures and shared parity fixture with `tclsh` and `run_script --quiet --tcl-version X.Y`. The focused test uses `cargo test --locked --manifest-path runtime/rust/Cargo.toml --test trace_semantics braced_array_reads_use_the_literal_element_for_lookup_and_traces -- --exact` with `TCL_TOMMATH_DIR` set to the manifest-pinned Tcl 9.0.5 library.

The owner recorded both complete standalone suites from an empty Cargo target on merge `de0b719b4a4c55b45137ff3fc447fe197898ae98`. The steward did not rerun the full suites or the no-libtommath build. #2996 is closed after the recorded replay and #2992 remains open for the separate residuals. [Pinned comparison data](pinned-replay.json) · [Owner's two clean suites](../../../2992/chunk-07/merged-runtime/README.md) · [Exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/3182#issuecomment-7837509095)
