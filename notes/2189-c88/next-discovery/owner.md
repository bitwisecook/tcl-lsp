# Callback precedence for C87

The fresh products were built for C88. `fresh-product-matrix.jsonl` records 45 oracle and product cells, including exit, stdout and stderr. The exact executable paths, hashes and times are in `manifest.txt`.

A callback that provides the requested version without registering a loader succeeds on all five reference releases and current TclVM. Standalone reports an unfound package and retains the direct provide.

Tcl 8.4 and 8.5 check a direct provide before selecting an eligible loader. An accepted provide returns without invoking it. A conflicting provide raises a version conflict and remains recorded. Tcl 8.6 and later select the eligible loader first. The combined mismatch and combined conflict fixtures both run the loader and report `WRONGPROVIDE`, with no version left recorded. TclVM uses legacy ordering for every release. Standalone takes the retry loader on every release and does not validate it when a direct provide is already present. The independent C88 selection and retry fixtures are green for callbacks that only register a loader.

Add a release predicate in Tcl dialect and consume it when the runtime handles successful discovery. Select a retry loader once. On modern releases pass it through the C88 completion policy, and use the directly provided version as a fallback when no eligible loader exists. Preserve the precedence of errors returned by the callback. The focused tests and candidate will remain separate from the C88 branch.

The ineligible loader control raises version conflict on all five releases, retaining the directly provided 1.0 and leaving the loader untouched. The test-first and implementation patches apply in sequence off tree. Cargo and formatting remain pending.
