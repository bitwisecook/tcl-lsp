# #2611 / C6 — group 14

Owner: group 14 agent. Fresh debug server from rust 79857da2 (+ #2584 lens-only change), LSP 0-based.

exact.tcl (`namespace export wo*`): References at `proc work` (1:9) → 1:9 decl, 5:11 `tool work`.
Rename to `job` edits 1:9 and 5:11 only, leaving `wo*`; `tool job` then fails (C6).
literal-control.tcl (`namespace export work`): rename edits 1:9, 2:21 (export word) and 5:11.
