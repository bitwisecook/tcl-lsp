# Replay of PR #3661 after its merge

`rust` `e7bc2978d023a3d6ba9f34c1ac065c0fc5fd8ffc`, a clean build (`target` deleted first), 2026-12-30.

- `replay.py BIN` runs the repro of 28 issues and the reads of #3126: diagnostic cases under Tcl 8.6 and 9.0, `tcl opt` programs before and after, and the iRules cases. tclsh 8.6 with Tcllib 2.0 runs each Tcl script. No BIG-IP ran the iRules.
- `replay.txt` is its output: all right. The last form of #3126 (a write trace that unsets the variable) is known to be open and stays silent.
- v2.2.7, and `rust` `bbe237a204` from before the PR, fail in every issue but those that only one of them has.
- #3146: `lsp-3146.txt`, the settled language server from the same tree (`tcl_probe.py lsp diagnostics --settle`). The first file is the repro; in the second an earlier test sets another variable.
- #2290: the steward ran the report's own file, which is not in this repository. No W210 under 8.6 or 9.0.
