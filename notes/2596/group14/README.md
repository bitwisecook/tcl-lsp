# #2596 — group 14

Owner: group 14 agent. Fresh debug server from rust 79857da2 (+ #2584 lens-only change), LSP 0-based.

exact.tcl (the issue's oracle program, `puts [[Kid new] greet]`; tclsh 8.6.18 / 9.0.5 print `kid>b`):
References at Kid's `method greet` (5:11) → declaration only. Rename to `hello` edits 1:11 and 5:11 only.
variable-receiver.tcl (`set k [Kid new]; puts [$k greet]`): references include 8:9.
constructor-receiver.tcl (`puts [[Solo new] greet]`, no `next` at all): references → declaration only.

The gap is the constructor-substitution receiver `[Cls new] m` / `[Cls create x] m`, not `next`. It lives in
the same `scan_obj_method_region` Cmd-kind receiver branch that group 4 is extending for #2599
(`[self class] m`, `[info object class $o] m`). Waiting for that PR to land on rust before changing it.
