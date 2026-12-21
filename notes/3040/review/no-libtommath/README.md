# C241 standalone fallback and doctests

The no-libtommath and all-features doctest jobs on `1553a9255` failed with unresolved `crate::expr` imports from `interp.rs` and `cmd_oo.rs`. The detached fallback build reproduces both imports failing because `expr` is gated by `have_tommath`. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50775430533) · [Local reproduction](no-tommath-1553a9255-red.log)

The existing owned object wrapper now lives in the always-built object module. The expression module re-exports the wrapper and retains its expression API. The ensemble and TclOO paths retain the same owned references independently of the numeric backend.

On `074c504f8603328e6bcc0193cafe7144a967cbf8`, `make runtime-rust-test-no-tommath` passed 874 tests across 30 targets, including the dict and TclOO forward regression. With libtommath absent, `cargo test --workspace --all-features --doc --no-fail-fast` passed 53 doctests across 48 targets. The worktree used its own Cargo target with `CARGO_PROFILE_TEST_DEBUG=0`. [Fallback suite](fallback-summary.log) · [Workspace doctests](workspace-doctests-summary.log)

With the pinned Tcl 9.0.5 libtommath source enabled, the corrected standalone build passes all 1,066 repository tests and the supplemental representation probe. Both direct dict and TclOO forwarded calls preserve the input dictionary without a string representation on 8.6, 9.0 and 9.1. Fresh TclVM and standalone match the previous expected results in all 55 cases across five Tcl pins, including the Q00.20 procedure and Q00.26 controls. The freshness-checked CLI retains the expected W001 after restoring the map. [Engine suite](engine-summary.log) · [Representation check](representation-summary.log) · [Pinned results and binary hashes](pinned-replay.json) · [Fresh CLI](cli-probe.log)

Published `074c504f8` on `fcdd6e7e4` after both local gates. `make rust-check` passed with all 393 command backings and `make prep-pr` passed all 30 smoke tests. The ten supplemental five-pin use cases preserve the previous standalone outputs, including the approved ordinary double-abbreviation wording. [Supplemental cases](usage-pinned.json) · [Exact CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50787068790) · [Exact review request](https://github.com/bitwisecook/tcl-lsp/pull/3069#issuecomment-7910039825)

The steward added #3222 under Q00.28. The Q10.6 runtime queue waits for its clean merged replay.
