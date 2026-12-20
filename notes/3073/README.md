# Idle interpreter unwind cancellation

The 20:45Z independent validation reproduced the original C234 results and found that both runtimes clear an idle child's `-unwind` request after the first attempted evaluation. Tcl 8.6–9.1 keep the request in force. Plain idle cancellation is consumed once. An unwind requested while evaluation is active clears when that evaluation finishes. [Independent receipt](../release-2.2.8/validation/chunk-10/REPORT.md)

Chunk 10 is working on `codex/2.2.8-10-3073` at base `d2c967d87`. Fail-first commit `4964b66f8` ports `cn03`, `cn04` and `cn11` as shared file and stdin parity fixtures. `d9556aaa1` adds controls for valid hidden dispatch and the existing reset when evaluating the canceled interpreter's ancestor. Expected output comes from the five manifest-pinned C Tcl shells. Fresh product baseline builds are running.

Fresh TclVM and standalone products both fail every supported-release comparison for the three new fixtures. The 12 expected legacy executions match exactly across Tcl 8.4.20 and 8.5.19. The valid hidden-command cases also show TclVM bypassing cancellation and the standalone consuming it once. [Raw output](baseline/baseline-pinned.json) [Product hashes](baseline/baseline-products.sha256)

The candidate moves flag cleanup into the shared completion of an evaluation that actually started. A readiness failure leaves the unwind in force. The TclVM hidden-command adapter now checks readiness after resolving the hidden token. Fresh candidate builds are running at `91be4b29a`.

Fresh TclVM and standalone at `d391c2652` match all 30 idle controls against the five pinned Tcl releases. They also match all 24 original supporting-release executions, 60 prior review controls, ten interpreter-tree event controls and six active-unwind recovery executions. All 20 legacy refusals retain the product output recorded by independent validation. `042642628` documents the active and idle distinction in the child-interpreter contract. The release gates and full touched suites remain pending. [Comparison summary](candidate/candidate-all-controls.log) [Idle matrix](candidate/c258-idle.json) [Product hashes](candidate/candidate-products.sha256)

The exact Rust gate passed on `31925b516`, synced to `fdeecbe76`. All 393 core command backings agree. Prep-pr and the refreshed owner and product suites follow. C258 remains last in the runtime merge sequence. [Gate receipt](candidate/rust-check-31925b516.txt)

## Refreshed runtime replay on `31925b516`

Fresh TclVM and standalone builds match 130 stdout, stderr and process-status comparisons, comprising the 30 new cases, all 24 original supported-release cases, six active-unwind recovery cases and 70 cancellation and interpreter-tree review cases. All 20 recorded Tcl 8.4 and 8.5 refusals are preserved. The Rust gate already passed on this head. Prep-pr, full owner suites and the fresh CLI probe remain before publication. [Exact product receipt](candidate/31925b516)
