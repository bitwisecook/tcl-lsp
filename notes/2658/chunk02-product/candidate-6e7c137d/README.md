# C3 staged candidate 6e7c137d

Both local gates and all 30 smoke tests passed. Two source-observer controls and one CLI test passed at the source-identical b41bc66b revision, before regenerating the registry inventory.

The fresh replay matched all 38 CLI and settled LSP pairs across Tcl 8.6 and 9.0, with zero suppressed W210. The 75 baseline and 20 computed-trace controls matched the pinned Tcl runs. The staged candidate depends on the ordered-existence change.
