# Standalone runtime prerequisite for C242

[PR #3182](https://github.com/bitwisecook/tcl-lsp/pull/3182) merged into `rust` at `de0b719b4a4c55b45137ff3fc447fe197898ae98`. All eight required checks passed on `a44f50baa694eb28871674d4a8995f6756c6a99e`. Exact-head review completed with zero findings and open threads. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50274970749) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3182#issuecomment-7837509095)

A clean empty Cargo target in the detached merge worktree built the standalone runtime twice. `make runtime-rust-test-no-tommath` passed 872 tests. `make runtime-rust-test` passed 1,064 tests using the manifest-pinned Tcl 9.0.5 libtommath, including the complete shared Tcl file and stdin parity suite. The dedicated braced array trace regression passed in both configurations. [Clean replay output](replay.txt) · [Issue receipt](https://github.com/bitwisecook/tcl-lsp/issues/2996#issuecomment-7838267030)

The native witness and trace agree across eight Tcl releases from 8.4.20 through 9.1.0. [Red and green comparison, fixtures and native output](../review/resume-4409034e/runtime-braced-owner.md)

The C242 head `1583be928b9a6827fe67a3b6f8b8d6f41de41552` syncs this merge. The only incoming files are `runtime/rust/src/interp.rs` and `runtime/rust/tests/trace_semantics.rs`. The C242 diff is unchanged, so both local gates on `8707c4e46` carry forward under Q05.5. [Exact-head C242 CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50280167630) · [Exact-head review request](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7838228913)

The refreshed C242 exact-head review completed without findings or unresolved threads. The C242 CI run then found a new dependency gate failure against the base lockfile. [C242 evidence](../review/resume-4409034e/wasmtime-cargo-deny.md)
