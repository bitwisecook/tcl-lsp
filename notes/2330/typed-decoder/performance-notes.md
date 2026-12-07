# Source-decoder validation

The test-first branch starts at `197a9fb28`. The input file read remains once per consumer. A validated UTF-8 fast path returns a borrowed Rust string. Standalone uses its original bytes and TclVM uses the string directly. Converted input retains the existing TclText. TclVM preserves the raw input separately for artifact identity.

Existing files under `text-boundaries.7lyXRd` have pinned Tcl 8.6.18 and 9.0.5 receipts. Both read CR, CRLF, BOM and an EOF sentinel as expected, including an ignored invalid byte after UTF-8 or UTF-16 EOF. Only Tcl 9 rejects the malformed trailing UTF-16 byte without the sentinel. Tcl 8.6 converts it to U+FFFD. The staged source parser uses no new encoding tables.

The microbench uses 192 MiB of input at each size and encoding case. The best common UTF-8 and ASCII run used cache-local chunks for the marker and CR search. CRLF was slower at 1 MiB in this capture. Hold off on a product speed claim until the source-loading replay and an uncontended benchmark run. The character validation remains the Rust standard library implementation. No formal speed threshold has been encoded in a test.
