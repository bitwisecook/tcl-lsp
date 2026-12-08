# #2427 — T100 lost when the procedure also runs before the constructor

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on rust 79857da2 (+ #2382 folding change) binary
`target/debug/tcl` mtime 2026-12-08T21:26:56Z; `tcl_probe.py diag --require-fresh --show-suppressed --dialect tcl8.6`.

## Reproduction (1-based line:col)

- `i2427_issue.tcl`, `i2427_mixed.tcl`: no T100 (only W101, W302, W120).
- `i2427_late.tcl` (no early call): T100 at 3:10 `Tainted variable $value flows into eval` — expected also for the mixed programs.
- `i2427_early.tcl` (early call only): no T100, correct.
- An unresolved `.user` dispatch does not make the command table opaque here (`i2427_probe_unknown_dispatch.tcl`,
  `i2427_probe_other_proc.tcl`, `i2427_probe_unnamed_early.tcl` all keep T100 at 3:10); only a named early run of the
  procedure itself withdraws the receiver.
- No Tk interpreter is built here. Tk-free analogue `i2427_tkfree_runtime.tcl` (late `proc .user`) on tclsh
  8.4.20–9.1.0: `first 1 {invalid command name ".user"}` then `eval reached` — the later call reaches the sink.

## Cause

`global_instance_classes_with` (interprocedural.rs ~946–1038) uses one horizon per procedure,
`invocations.named(qname)`, the earliest eager run (`interprocedural/eager.rs`: `named` keeps the min in `note`
and the transitive closure). The caught early run precedes `entry .user`, so the receiver's class map is empty and
the body is analysed once.

## Planned fix

Keep every run position in `EagerInvocations` (`named()` still returns the first for `may_run_from` and
`DefinitionReach`), and join the per-run receiver states by class-set union in `global_instance_classes_with`.
Class facts only add taint, so the union is sound; conflicting classes still abstain. Flag to groups 6/7: a newly
known receiver can add `configure -textvariable` defs through `enrich_instance_taint_cfg`.
