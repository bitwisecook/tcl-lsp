## Summary

Addresses #2189. The umbrella remains open for other package-discovery and runtime differences.

Use one Tcl release policy in TclVM and the standalone runtime when a selected `package ifneeded` loader attempts to provide its package. Tcl 8.4 accepts any provided version that satisfies the original request. Tcl 8.5 and later require the selected loader's version. A failed provide clears the invalid provided version and retains its registration for a subsequent require. Error frames use the unnamed Tcl 8.4 form or the named Tcl 8.5+ form.

The standalone success path reuses the existing selected key without copying its version and borrows valid version spellings for comparison. Separate follow-ups cover discovery callbacks that provide a package directly, standalone `package forget`, Tcl 9 package file provenance and ordinary standalone loader errors.

## Validation

| Issue | Reproduced | Interpreter verdict | Test fails before fix | Repro after fix matches expected | Differential check |
| --- | --- | --- | --- | --- | --- |
| #2189 loader validation | yes | Verified under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. A failed provide retains its loader registration and reruns it on the second require. | yes, seven focused controls | yes for the cases in this PR | pass across 50 selection rows and five retry/frame rows per product |

The fresh baseline captures 3 native and 32 standalone mismatches across the 50 selection rows. The candidate eliminates all 35. Both products also match stdout, stderr and exit for the five retry and error-frame rows. The unmodified Tcl 9.0.5 upstream `package.test` has the same 381 passes, eight upstream skips and 14 case failures before and after. C Tcl has 395 passes, eight skips and zero failures. The exact failing case set is unchanged.

The complete touched-crate suites passed with 207 dialect, 1,744 TclVM, 39 TclVM CLI and 1,025 standalone runtime tests with libtommath. The 840-test no-libtommath suite also passed. The first CI run found that the shared fixture used `expr`, which is unavailable without libtommath. The updated fixture uses `string match`, and the original and revised fixture results agree across all five C Tcl releases and both products. Strict workspace Clippy, `make rust-check` and all 30 `make prep-pr` smoke tests passed. The CLI assertion runs in the existing top-level end-to-end test target.

## Commands

```sh
cargo build -q -p tcl-vm-cli
cargo build --manifest-path runtime/rust/Cargo.toml -q -p tcl-runtime --example run_script
cargo build -q -p tcl-vm --example run_test
TCL_LIBRARY="$PWD/tmp/tcl9.0.5/library" target/debug/examples/run_test "$PWD/tmp/tcl9.0.5/tests/package.test"
cargo fmt --all
cargo fmt --manifest-path runtime/rust/Cargo.toml
cargo test -q -p tcl-dialect
cargo test -q -p tcl-vm
cargo test -q -p tcl-vm-cli --test top_level_e2e tclvm_tcl84_accepts_an_unconstrained_ifneeded_version_mismatch -- --exact
cargo test -q -p tcl-vm-cli
make NPROC=1 runtime-rust-test
make NPROC=1 runtime-rust-test-no-tommath
cargo clippy -q --workspace --all-targets -- -D warnings -A clippy::assert_is_empty
make NPROC=1 rust-check
CARGO_BUILD_TARGET=x86_64-unknown-linux-gnu make NPROC=1 prep-pr
```

The tcl-probe cherry-picks are already shared through `rust`. This runtime check uses the products and real Tcl interpreters directly.

The exact repro and retry scripts are included with the product receipts. The [remaining ordinary standalone error fixtures](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/c44/ordinary-errors) are recorded separately.

[Before and after outputs and exact repro scripts](https://github.com/bitwisecook/tcl-lsp/tree/codex/audit-checkpoint-166b8926/notes/2189-c88/validation)
