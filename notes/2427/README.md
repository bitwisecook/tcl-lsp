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

## Change (branch `claude/group10-2427`, commit c7d5b835 on rust ad097fb3)

- `interprocedural/eager.rs`: `EagerInvocations::named` keeps every run position (`BTreeSet`); the closure unions
  callers' runs into callees; `named()` still answers the first (for `may_run_from` and `DefinitionReach`);
  `runs()` lists them all.
- `interprocedural.rs`: `global_instance_classes_with` asks `instance_classes_before` for the receiver state
  before every needed horizon in one forward pass (direct statements in order, nested constructors as kills,
  nested command-table/Tk teardown as a clear), then unions a procedure's per-run states, class sets unioned
  per receiver. A receiver two runs see as different classes keeps both, and `unique_instance_class` abstains.
  Class facts only add taint sources, so the union is the may-flow answer.
- Tests: `tests/taint.rs::a_caught_early_call_does_not_withdraw_the_receiver_from_a_later_call` (direct, through
  another procedure, label-then-entry abstains) and `cli.rs::diag_reports_the_receiver_a_later_run_reads`
  (T100 at 3:10, and 4:10 with `package require Tk`).
- Not changed: a run the load makes through an unnamed (computed) call is still not a horizon, as before.

## Validation (branch head 16efca5a on rust 6ece234d)

- Red first (rust's `interprocedural.rs`, `interprocedural/eager.rs`, `taint.rs` on the head):
  `cargo test -p tcl-cli --test cli diag_reports_the_receiver_a_later_run_reads` exit 101, rows W101 3:10, W120 6:1,
  W302 5:1 and no T100 (`red-test.log`); fresh `tcl diag --dialect tcl8.6` and settled LSP: no T100 on
  `i2427_issue.tcl`/`i2427_mixed.tcl`, T100 3:10 on `i2427_late.tcl`, none on `i2427_early.tcl` (`red-probes.log`).
- Green: test passes (`green-test.log`); CLI and settled LSP T100 at 3:10 (issue), 4:10 (mixed), 3:10 (late), none
  (early) (`green-probes.log`).
- tclsh 8.4.20–9.1.0 Tk-free analogue: `oracle.log`.
- `cargo test -p tcl-compiler` exit 0 (10528 passed, 6m15s); `cargo test -p tcl-cli` exit 0 (352 passed, 12m52s).
- `make rust-check` exit 0 (6m23s), `make prep-pr` exit 0 (3m15s), clean tree.

PR [bitwisecook/tcl-lsp#2858](https://github.com/bitwisecook/tcl-lsp/pull/2858).

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2858 head 154784cc.
