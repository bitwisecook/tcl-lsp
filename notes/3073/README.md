# Idle interpreter unwind cancellation

The 20:45Z independent validation reproduced the original C234 results and found that both runtimes clear an idle child's `-unwind` request after the first attempted evaluation. Tcl 8.6–9.1 keep the request in force. Plain idle cancellation is consumed once. An unwind requested while evaluation is active clears when that evaluation finishes. [Independent receipt](../release-2.2.8/validation/chunk-10/REPORT.md)

Chunk 10 is working on `codex/2.2.8-10-3073` at base `d2c967d87`. Fail-first commit `4964b66f8` ports `cn03`, `cn04` and `cn11` as shared file and stdin parity fixtures. `d9556aaa1` adds controls for valid hidden dispatch and the existing reset when evaluating the canceled interpreter's ancestor. Expected output comes from the five manifest-pinned C Tcl shells. Fresh product baseline builds are running.

Fresh TclVM and standalone products both fail every supported-release comparison for the three new fixtures. The 12 expected legacy executions match exactly across Tcl 8.4.20 and 8.5.19. The valid hidden-command cases also show TclVM bypassing cancellation and the standalone consuming it once. [Raw output](baseline/baseline-pinned.json) [Product hashes](baseline/baseline-products.sha256)

The candidate moves flag cleanup into the shared completion of an evaluation that actually started. A readiness failure leaves the unwind in force. The TclVM hidden-command adapter now checks readiness after resolving the hidden token. Fresh candidate builds are running at `91be4b29a`.
