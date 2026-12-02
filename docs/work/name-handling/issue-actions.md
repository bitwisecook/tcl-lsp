# Current naming issue actions

The 3 November external-reporter sweep fixed or guarded #2506, #2503, #2499, #2497, #2289, #2507, #2288 and #2181, and added regressions for the reports already correct on `work` ([issues.md](issues.md#external-reporter-issue-sweep--3-november-2026)). No issue state was changed. #2505's proc-body residual and W105 emission were fixed afterwards.

The 2.2.6 backports landed on `rust` after all required checks passed. The 21
reports received individual commit references and comments and remain open.
The acceptance work below applies to `work`. [Release backports PR #2561](https://github.com/bitwisecook/tcl-lsp/pull/2561)

- **#2290** The current Tclmeasure source and the historical source matching
  the report's line numbers produce neither reported W210 on `work` across
  the five Tcl profiles. The reduced fixture still produces both false
  warnings on the compared `work` baseline. The paired tests protect the two
  genuinely undefined reads. Plan item 554 tracks proving the safe case.
  [Reduced fixture and Tcl results](../../../evidence/tcl/guarded-variable-reads.md)
- **#2242** `work` publishes the pack `cad box` E002 in the tested default
  document. The existing protocol test fails its separate core `string length`
  E003 control. Plan item 555 covers both when a pack is loaded.
- **#2181** The pack's body command and expression variable and operator
  retain their tokens on open, edit and reopen in the native protocol.
- **Jim Tcl** Live editor and project settings have separate protocol checks.
  The existing Jim sample's instance-head W307 on `work` remains an
  acceptance case under item 197. The pinned Jim interpreter resolved the
  method on an instance command. [Jim Tcl execution evidence](../../../evidence/tcl/jim-static-proc-and-object-dispatch.md)

Follow-up validation passed the seven external binding tests, the 15 W101
tests, both Jim configuration tests and the SpecTcl token lifecycle test.
`make check-tcl-evidence` passed. Branch-wide `make rust-check` and
`make prep-pr` validation on `work` remains pending.

[#2286](https://github.com/bitwisecook/tcl-lsp/issues/2286) stays OPEN. Its unchanged original selector ran first in M12 and passed in 71.841791191 seconds within the original 180-second budget. This does not close the complete issue acceptance, other naming consumers or required negative/import/shared-read/refusal obligations. Preserve both original `$absent` expectations and original init/Tcltest/support pairings.

Latest executed ordinary M12 is frozen to `c9e826a23972590699a87d248c43a957858831ee23`: **1,546 controls; 1,133 PASS, 410 FAIL, one TIMEOUT, two NOT_ACCEPTED_RUN_COUNT**. All 1,491 predecessors remain, with four gains, zero prior-PASS regressions and zero drops. The 55 additions are 53 PASS and two FAIL. Seven original EPERM aborts and their exact successful permission repairs remain separate. Two nested Host raw-exit-zero runs remain rejected by the unchanged single-run guard. Its fresh single-job build produced 23 test binaries with zero compiler errors in 678.804699595 seconds. No newer execution follows from this audit.

Runtime174, VM133, Formatter88 and integration55/15 remain **UNEXECUTED**. The full proof checker on frozen 6294 failed with 2,128 structural errors; no current green proof gate exists. Required current owner/proof/generated checks, `make rust-check` and `make prep-pr` remain red or unrun. No PR, issue closure or merge acceptance is supplied.

Only Root updates GitHub, after concrete published source and complete issue-specific acceptance. Closed issues #2287, #2300 and #2450 retain their original scoped published receipts; do not reopen or extend their acceptance from this audit. Preserve their regressions and the other closed-issue cases catalogued in [issues.md](issues.md).

Issue metadata is 449 reads / 97 OPEN / 352 CLOSED as of 2026-10-15 11:06:53 UTC. All 103 additional hits have report-scope classification; current source/selector/acceptance mapping remains separate. No issue state was changed here. Do not infer 97 remaining naming issues or derive migration counts from issues.

Before closing #2286, execute the unchanged original program plus actual positive/negative/import/shared-read/refusal controls with matching original provider libraries/harnesses, retain all assertions/budgets, and establish the full issue acceptance. No closure or PR is warranted now.
