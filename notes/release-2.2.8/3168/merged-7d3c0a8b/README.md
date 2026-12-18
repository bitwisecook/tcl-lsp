# #3168 (C331): post-merge verification on `rust` 7d3c0a8b

PR #3183 merged at `rust` 7d3c0a8b (head baee9665) on 2026-12-18 under Q10.2.

**Fix.** The C52 narrowing from #3149 (`linked_locals`) now applies only when every command the caller runs reaches a module procedure, or a registry command with no `CommandPrefix` argument (`CfgBuilder::runs_only_known_bodies`). Otherwise every plain name counts, as before #3149.

**Regression test.** `opt_keeps_a_local_that_an_unresolved_call_may_link` covers 9 forms on tclsh 8.4–9.1:
- a computed head: `$c`, `{*}$c`;
- a direct call to `linkg`;
- an ensemble, by export and by `-map`;
- a TclOO method, a forward, and `[C new] l`;
- an object created after the procedure.

It was red first on 8.4, where `return 1` printed 1 and tclsh printed 2.

## Post-merge replay

The replay ran from a clean release build of 7d3c0a8b (`postmerge.sh`, `postmerge.log`).

| Check | Result |
|---|---|
| Steward harness, all 1,135 fixtures (`notes/release-2.2.8/validation/chunk-03-3001/`), `full` on 8.4–9.1 | 5,664 MATCH, 11 MISMATCH |
| Steward harness, the 275 `agg` fixtures, `aggressive` on 8.6/9.1 | 548 MATCH, 2 MISMATCH |
| The 12 N1 fixtures | all match |
| #3149 replay: 56 scripts × 8.4–9.1 × 5 profiles | 1,400/1,400 identical after normalising line numbers and file names |
| C52 witness | folds in 20/25 cells, unchanged from #3149 |
| Repros p1–p3 | match tclsh on every release that supports them |
| `value_transfers_cli_opt`: the C331 test and #3149's C52 test (3 folds, 5 controls) | pass |

The 13 remaining mismatches are pre-existing and do not come from #3149:
- `h_qual_caller_write3` is E1, #3169. It also mismatches on the steward's base binary.
- `e_compup__cond` and `e_compup__dead` come from the extended set. The shape is a callee doing `set v n; upvar 1 $v x; incr x`, called in an `if` condition (`if {[ginc]} {}`). The condition path gives no def and no opacity, and the C52 filter is not involved: the callee's global summary there is empty. `while`, `set r [...]` and `catch` are fine. Reported to the steward as Q03.5.

The pre-merge run on e82ab3bf gave the same counts (`premerge-sweep.sh`).
