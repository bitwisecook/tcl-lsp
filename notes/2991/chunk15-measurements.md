Measured on `rust` `efd65ec11` (plus test-tooling commits that do not touch the product crates), with `scripts/dev/agent-build-env.sh`. The slowdown does not occur there, and the size difference is debug information.

Workload: `tcl opt --dialect tcl8.6 tmp/tcl8.6.18/tests/expr.test`.

| Build of `target/debug/tcl` | Size | `.debug_*` | `.text` | User time |
| --- | --- | --- | --- | --- |
| A: `cargo build -p tcl-cli` | 258.6 MB | 0 | 94.6 MB | 38.0, 31.0, 31.9 s |
| B: `cargo test -p tcl-cli --test report --no-run` | 441.2 MB | 182.2 MB | 94.7 MB | 35.8, 33.6 s |
| C: `cargo test --workspace --test report --no-run` | 446.2 MB | 184.1 MB | 96.0 MB | 35.2 s |
| D: `cargo build -p tcl-cli -p tcl-lsp-server` (the original command) | 258.6 MB | 0 | 94.6 MB | 32.7 s |

- D is byte-identical to A. The output of all four is identical.
- **Size:** `[profile.test]` sets `debug = "line-tables-only"`, while the helper sets `CARGO_PROFILE_DEV_DEBUG=0` for the dev profile only. An integration test rebuilds `target/debug/tcl` under the test profile, so it gains the line tables.
- **Features:** a workspace test build does unify more features into the binary (`salsa` `rayon` and `salsa_unstable`, `tcl-lexer` `html`, `tcl-irules` `test-instrumentation`, `tcl-lsp-core` `truth-table`). They add 1.4 MB of code. C and A, run side by side, took 35.2 s and 31.9 s, which is inside the 31.0 to 38.0 s that A alone varies by.

The fast 6.8 s binary of the original report is not explained: its commit `c509f3bf8` is no longer available. The audit's own notes for #2247 already show that a plain `cargo build -p tcl-cli --bin tcl`, without tests, took 31.9 s as well, so test builds were not the cause.

No change is needed, so I am closing this as not reproducible. Compare timings only between binaries built with the same command.
