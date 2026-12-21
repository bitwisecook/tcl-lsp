# C241 standalone fallback and doctests

The no-libtommath and all-features doctest jobs on `1553a9255` failed with unresolved `crate::expr` imports from `interp.rs` and `cmd_oo.rs`. The detached fallback build reproduces both imports failing because `expr` is gated by `have_tommath`. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50775430533) · [Local reproduction](no-tommath-1553a9255-red.log)

The existing owned object wrapper now lives in the always-built object module. The expression module re-exports the wrapper and retains its expression API. The ensemble and TclOO paths retain the same owned references independently of the numeric backend.

On `074c504f8603328e6bcc0193cafe7144a967cbf8`, `make runtime-rust-test-no-tommath` passed 874 tests across 30 targets, including the dict and TclOO forward regression. With libtommath absent, `cargo test --workspace --all-features --doc --no-fail-fast` passed 53 doctests across 48 targets. The worktree used its own Cargo target with `CARGO_PROFILE_TEST_DEBUG=0`. [Fallback suite](fallback-summary.log) · [Workspace doctests](workspace-doctests-summary.log)
