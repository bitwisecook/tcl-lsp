# 2.2.8 final RC verification in progress

The detached release source is `033572f50c298ed5e0fb90f63aa8b43221aa874e`, the independently accepted #3220 merge. The whiteboard has frozen unmarked merges for this replay. The previous RC and its receipts remain in the parent directory.

All 417 current native Tcl and Jim comparisons passed. The Tcl shell patchlevels are 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The latest upstream stable Jim tag is 0.84 at `d5243a25c488dfe751ef218828f13516e04ea2ba`. Executable digests, archived expectations and raw outcomes are in the [native receipt](native/README.md).

The [GitHub sweep](inventory-state.json) confirms all 29 external inventory issues are still closed. The eight closures since 20 December were maintainer-filed work already recorded in the tracker. #3227 is open in editor intake. #2577 stays with the reporter.

The local release CLI and server built from an empty target and the CLI reports `2.2.8-rc.1+g033572f5`. The source tree remains clean. The product replay is underway. [Build identity](build.json) · [Binary hashes](binaries.sha256) The applicable product matrix has 506 comparisons across diagnostics, editor responses, pack lifecycle, completion and case-file controls.
