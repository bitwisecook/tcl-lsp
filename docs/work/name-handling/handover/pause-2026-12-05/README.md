# Crate-split lane parked, 5 December 2026

The owner parked the crate-split lane (Now 5 of the [plan](../../plan.md)) on 5 December 2026. No job from this lane is running; no worktree or uncommitted work is held. Everything below is on `work` at `8dde75d6ee` or later.

## State

Now 4 is complete (278, 250, 279, 253, 282, 254, 255, 117b). Now 5 so far:

| Item | Status | Handover |
|---|---|---|
| 292 `tcl-compile` | in progress: split built; done-when lines 1 and 3 wait for 257, 258 and 50 (item 659) | [292](../292/README.md) |
| 256 `tcl-native-plan` | completed (632 folded in) | [256](../256/README.md) |
| 283 `#[doc(hidden)]` removal | completed (199 to 0; gate rejects new ones) | [283](../283/README.md) |
| 257 `tcl-diagnostics` | completed (639 folded in) | [257](../257/README.md) |
| 284 `tcl-optimiser` | completed (643 folded in) | [284](../284/README.md) |

Gates were 50 of 50 on the merged tree after 257 and 284.

## Checks not yet run

The rerun stopped after reproducing the missing `T100` on the item 257
diagnostic corpus when comparing `b22f650b07` with pre-258 `work`
(`4aaab76deb`). A fresh CLI build at post-258 `0250cdd1` reproduced the
missing warning on the original corpus input and the reduced item 663 fixture.
All 156 disassemblies matched on a reconstructed 39-file selection.
Clippy stopped with 18 findings in `tcl-compiler`. The xtask run reproduced
the four known failures and passed the `registry_axes` pin test.
The [257](../257/README.md#parked-check-rerun) and
[284](../284/README.md#parked-check-rerun) handovers record the details.

- Finish the bytecode, diagnostic and CLI optimise comparisons with the
  recovered corpora and archived item 283 outputs. The original diagnostic
  corpus includes the failing `foreachline.tcl` input.
  [Comparison scripts](../crate-split-comparisons/README.md)
- Compare LSP optimise output and rerun `tcl-codegen-it`, `tcl-vm-it`,
  `tcl-lsp-it` and `tcl-lsp-server-it` against item 283. Run the server's
  `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method`
  alone and isolate any other new server failure.
- Rerun clippy and xtask on the head that includes item 258.

Item 283 failure counts were 1,577 for `tcl-compiler-it`, 111 for
`tcl-codegen-it`, 42 for `tcl-vm-it`, 1,380 for `tcl-lsp-it` and 37 for
`tcl-lsp-server-it` (timing-flaky).

## Next, in order

1. 285: iRules rules into `tcl-irules` through `tcl_diagnostics::rules` (257 defined the interfaces; nothing registers a `RuleSet` yet; `irules_event_checks` still sits in `tcl-diagnostics`).
2. 258 `tcl-unit`, then the edge swaps 631, 660, 661 and 662, then 286 and 287.
3. 291 (the LSP lane's 288–290 and 314–319 belong to the other session).
4. 293, 294, then 317, then 295.
5. 495 with 118b and 119.
6. The Now 5 end-of-stage pass: full gates, all `-it` failsets against the 283 baselines, oracle runs, atlas republish.

Follow-up items still open: 564, 572, 573, 582, 602, 603, 612, 613, 614, 630, 641, 642, 659, 660, 661, 662, 663.

## Open questions for the owner

- The 11 back-edges recorded by item 251.
- The two item 272 tests rewritten in place.
- The AGENTS.md `CARGO_INCREMENTAL` conflict.
- Dependabot alert 25 (low).

## Hazards

- The shared target directory fills the disk during parallel `-it` runs. Use `scripts/dev/prune-targets.py --keep 1` while cargo is idle and leave `target/debug/build` directories under the script's policy.
- The shared target can serve a stale rlib from a sibling checkout; rebuild before trusting a surprising failure.
- Three 255 wip commits (`fc517f7d5e`, `f8166c50d5`, `e7e7f30310`) and the 257 merge `e69d0feb05` lack trailing trailers; fixing them would need a force-push, so they stay.
