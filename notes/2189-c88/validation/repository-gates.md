# Package loader push gates

The first strict Clippy run found unnecessary raw-string hashes in a test. The corrected test passed, and rust-check then identified that the new test binary was absent from the CI shard manifest. The regression moved into the existing top-level CLI test target and now uses its stdout, stderr and status assertion. Its focused rerun and all 39 TclVM CLI tests pass, and the complete strict Clippy and rust-check reruns pass. The source tree's existing shard assignments now pass their coverage check without extra test binaries.

After the move, the 50-row product replay still matches all 100 native and standalone results. Five additional retry and error-frame fixtures also match both products. Hashes and the focused output are adjacent to this note. The final prep-pr smoke suite passed all 30 selected tests. Commit 575c2335c is open in [PR #2771](https://github.com/bitwisecook/tcl-lsp/pull/2771).
