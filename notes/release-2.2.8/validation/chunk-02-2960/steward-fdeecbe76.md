# Independent duplicate-formal control replay

On 20 December 2026, the steward repeated the archived g06 and g07 fixtures with the isolated clean build of merged `rust` `fdeecbe76` previously used for [#940](../../940/steward-fdeecbe76/README.md). The fixtures omit the nested `info exists` read tracked by #3083.

All ten CLI/settled LSP pairs agreed on Tcl 8.4, 8.5, 8.6, 9.0 and 9.1. Reading the first formal’s caller target is clear. Reading the second reports one unsuppressed W210 at CLI 4:12 and LSP 3:11. The five pinned native shells returned success for the first read and the expected missing-variable error for the second.

The CLI used `tcl_probe.py diag --require-fresh --show-suppressed`. LSP used `tcl_probe.py lsp diagnostics --require-fresh --settle` with each fixture in its own workspace. [Binary hashes and exact results](steward-fdeecbe76.json)
