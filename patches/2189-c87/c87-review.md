# Standalone package rediscovery after the unknown callback

Pinned Tcl 8.6.18 and 9.0.4 both complete `package require direct 2.0` where its unknown callback directly provides 2.0. The archived standalone `run_script` reports a missing-package error while `package provide direct` shows 2.0. The direct recipe and both interpreter receipts are saved. A freshly built standalone reproduction remains to be run before modifying the product.

The extended control verifies success, version conflict, a callback that registers an ifneeded loader, the user-visible loader side effect when a callback both provides and registers, a missing package, and callback-error propagation. The direct-and-loader case sets its marker in C Tcl, so rechecking the provided state immediately after a callback would skip valid work. The native VM already checks the ifneeded selection before rechecking provided state. The candidate uses the same order in standalone and avoids a new read on the initial no-loader path.

Apply the product test first. The candidate is separate from the C78 callback-argument fix. If C78 has been applied, the test insertion around the existing negative-control group may need a context update. No product tests ran for this draft. The files are formatted for the standalone workspace's Rust 2021 edition.
