# #3065 preparation on merged #3212

Checkpoint `6e04143c91b100710614fb21e141fb4bd59e7bce` merges actual
`rust` `00af07f43983b3ff9b339ca98d23cbb5cccb86af` into published
`fa8728576af562153a942c981c0c3b75af16ef89`. The single conflict in
`rust/tcl-vm-cli/tests/top_level_e2e.rs` retains all 37 tests from
merged `rust` and both C25 regressions. The four-file patch on the
new base still stamps the nested list substitution and uses the
release fact for Tcl 8.5 operand-validation order.

Both local gates pass, including all 30 smoke tests. Fresh TclVM matches
all 30 #2545 list-expansion comparisons, all 77 #2958 comparisons and
all 65 #3009 controls on Tcl 8.4.20–9.1.0. Five CLI probes are fresh.
The C24 procedure command matches all six Tcl 8.5 array-for instructions
and all seven Tcl 8.6 instructions. The 39 TclVM CLI and 223 compiler
codegen cases pass.

- [Rust gate](rust-check.log) and [prep gate](prep-pr.log)
- [C25 pinned replay](pinned-2545.log), [#2958 controls](pinned-2958.log)
  and [#3009 controls](pinned-3009.log)
- [C24 disassembly](array-for-layout.txt), [bytecode comparison](bytecode-compare.txt)
  and [five fresh probes](fresh-probe.json)
- [TclVM CLI tests](vm-cli.log) and [compiler codegen tests](compiler-codegen.log)

The separate VM runtime rows C181, C184 and C185 stay with chunk 11.
