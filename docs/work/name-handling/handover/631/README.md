# Item 631 — unit-tier value queries

[Plan](../../plan.md) · [Step 13 design](../../../../design/compiler/crate-split/13-unit-and-db.md)

`tcl_unit::value_queries` owns the proven-value and original diagnostic
queries. The `ProcedureSummaries` implementation for `ModuleProcedures`
lives in `tcl-unit/src/interprocedural/transfer.rs`. The module ledger ranks
both at the unit tier. INT-e still owns the change to the shared summary
framework and its `ProcSummary` vocabulary.
