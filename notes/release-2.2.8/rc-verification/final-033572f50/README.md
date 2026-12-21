# 2.2.8 final RC verification

The detached release source is `033572f50c298ed5e0fb90f63aa8b43221aa874e`, the independently accepted #3220 merge. The whiteboard has frozen unmarked merges for this replay. The previous RC and its receipts remain in the parent directory.

All 417 current native Tcl and Jim comparisons passed. The Tcl shell patchlevels are 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The latest upstream stable Jim tag is 0.84 at `d5243a25c488dfe751ef218828f13516e04ea2ba`. Executable digests, archived expectations and raw outcomes are in the [native receipt](native/README.md).

The [GitHub sweep](inventory-state.json) confirms all 29 external inventory issues are still closed. The eight closures since 20 December were maintainer-filed work already recorded in the tracker. #3227 is open in editor intake. #2577 stays with the reporter.

The local release CLI and server built from an empty target and the CLI reports `2.2.8-rc.1+g033572f5`. The source tree remains clean. The product replay is complete. [Build identity](build.json) · [Binary hashes](binaries.sha256) All 506 product comparisons passed: 255 paired diagnostic comparisons, 91 #940 shimmer checks, 52 editor checks, seven #2181 lifecycle checks, 78 #2733 completion checks and 23 #2288 case-file checks. The #2286 case 2 fixture needed the Tcltest import context from the original file. The corrected five-profile rerun and both pinned full files passed. The first-pass mismatch and rerun are preserved. [Diagnostic receipts](diagnostics/README.md) · [Editor receipts](editor/summary.json) · [Totals](summary.json)
