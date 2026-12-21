# #3065 preparation on merged #3212

Checkpoint `6e04143c91b100710614fb21e141fb4bd59e7bce` merges actual
`rust` `00af07f43983b3ff9b339ca98d23cbb5cccb86af` into published
`fa8728576af562153a942c981c0c3b75af16ef89`. The single conflict in
`rust/tcl-vm-cli/tests/top_level_e2e.rs` retains all 37 tests from
merged `rust` and both C25 regressions. The four-file patch on the
new base still stamps the nested list substitution and uses the
release fact for Tcl 8.5 operand-validation order.

Both local gates pass on this exact head, including all 30 smoke tests.
The checkpoint is pushed to `codex/2.2.8-13-2545-sync`. The fresh replay
is running. #3065 retains `fa8728576` until its eligible turn.

[make rust-check](rust-check.log) · [make prep-pr](prep-pr.log)
