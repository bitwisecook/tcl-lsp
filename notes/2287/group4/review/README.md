# Codex P2 on PR #2828 (realm.rs:644): imports must follow rename/delete/alias

Oracle (pinned tclsh 8.4.20, 8.5.19, 8.6.16, 9.0.2, 9.1.0 agree):
- a.tcl: `proc test; rename test {}; namespace import ::tcltest::test` succeeds; `test` is ::tcltest::test.
- b.tcl: import, then `interp alias {} test {} ...`, then `namespace forget` leaves the alias.

Fix: `ImportScan::rebind` handles Define/Move/Delete/Alias/Unknown (occupy / vacate the slot).
Unit test `realm::tests::imports_follow_command_table_changes_2287`.
Red first (rebind reverted to Define-only): see ../red-review-rebind.log (`left: Rebound`, want `Command("tcltest::test")`).
Green: realm 28 passed.
