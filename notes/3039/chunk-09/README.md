# Tcllib 2.0 provider controls

Set `TCLLIBPATH` to the Tcllib 2.0 `modules` directory and run the [loaded, missing-package and class factory fixtures](../README.md) with Tcl 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0. The loaded fixture printed `1`. The factory fixture printed `::tcl::chan::core ::tcl::chan::events ::tcl::transform::core`. Both exited 0 with empty stderr on all six interpreters. The missing fixture exited 1 at the first missing superclass, and the three namespace-prefix package requirements failed independently. All 36 control runs matched. [Native results](native-results.json)

Sourcing the pinned module indexes on Tcl 8.5.19 registered `tcl::chan::core` and `tcl::chan::events` at 1.1. Tcl 8.6.18, 9.0.5 and 9.1.0 also registered `tcl::transform::core` at 1.1 and `fileutil::magic::filetype` at 2.0.2. Tcl 8.4.20 rejected the multi-version `package vsatisfies` guard.

The two CLI regressions failed on `e0ab8f2b7` with the expected W120 messages. The loaded case reported four warnings, and the missing case suggested `tcl::chan`, `tcl::transform` and `fileutil::magic`.

Nine fresh CLI and settled LSP pairs confirmed the baseline on the test-only revision `36f972b7f`. The two regressions then passed on candidate `c445dfe97`, and the same nine product pairs confirmed the fix. Both tools stay clear of W120 for the loaded superclass and direct factory controls. The missing case produces four W120 messages naming `tcl::chan::core`, `tcl::chan::events`, `tcl::transform::core` and `fileutil::magic::filetype`. The candidate files the commands under those providers and records their versions and core floors from the Tcllib indexes. [Baseline products](baseline-products.json) [Candidate products](candidate-products.json)

After syncing `rust` at `32922c361`, `5cfb362d7` passed all nine fresh product pairs and `make prep-pr` with 30 smoke tests. Codegen and the SpecTcl reference test passed, and repacking found no drift across the 25 goldens. The head is pushed to `codex/2.2.8-09-3039`.
