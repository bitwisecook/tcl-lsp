# Guarded Tcltest candidate at d21e95e0

The candidate incorporates the shared trace observation and the verified module and selected-script guards. Both local gates passed on this revision. Prep-pr ran all 30 smoke tests, including 14 LSP tests. The generated registry and value-transfer inventories agree. [Rust gate results](rust-gate-results.txt) · [Smoke test results](smoke-test-results.txt)

The gated worktree matched all 100 expected CLI and LSP source starts across the five Tcl profiles. Every pair agrees and none contains a suppressed W210. All eight extra settled Tcl 8.6 LSP controls match. The standalone untraced continuation has no W210 after the loop. Reachable direct, delayed and traced breaks retain their missing-read warning. The guarded-loop fixture retains both genuine reads and stays clear in both positive test spellings. [Product matrix](product.tsv) · [Comparison](comparison.log) · [Freshness evidence](provenance.log) · [Settled controls](settled-controls)
