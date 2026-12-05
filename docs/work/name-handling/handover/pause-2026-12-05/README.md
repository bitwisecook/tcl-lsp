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

These were stopped by the park and are the first thing to do on resume:

- 257: the CLI diagnostic-output comparison against the 283 CLI, the `tcl dis` comparison (8.4, 8.6, 9.0, 9.1), a clippy rerun, and a solo rerun of `tcl-lsp-server-it` `preview_tickets_e2e::document_features::a_pack_declared_configuration_member_declares_no_method` (new at 257; may be timing).
- 284: `tcl-codegen-it`, `tcl-vm-it`, `tcl-lsp-it`, `tcl-lsp-server-it` against the 283 baselines; `tcl dis` on the 39-file corpus; the before/after LSP and CLI optimise output; `cargo test -p xtask` rerun (`registry_axes` pin failure was seen before 257's fixes landed).

Baselines at 283: `tcl-compiler-it` 1,577, `tcl-codegen-it` 111, `tcl-vm-it` 42, `tcl-lsp-it` 1,380, `tcl-lsp-server-it` 37 (timing-flaky); `cargo test -p xtask` has 4 known failures. The comparison corpora, scripts and the item 283 baseline outputs are in [crate-split-comparisons](../crate-split-comparisons/README.md); the scripts reproduce the 283 baselines byte for byte.

## Next, in order

1. 285: iRules rules into `tcl-irules` through `tcl_diagnostics::rules` (257 defined the interfaces; nothing registers a `RuleSet` yet; `irules_event_checks` still sits in `tcl-diagnostics`).
2. 258 `tcl-unit`, then the edge swaps 631, 660, 661 and 662, then 286 and 287.
3. 291 (the LSP lane's 288–290 and 314–319 belong to the other session).
4. 293, 294, then 317, then 295.
5. 495 with 118b and 119.
6. The Now 5 end-of-stage pass: full gates, all `-it` failsets against the 283 baselines, oracle runs, atlas republish.

Follow-up items still open: 564, 572, 573, 582, 602, 603, 612, 613, 614, 630, 641, 642, 659, 660, 661, 662.

## Open questions for the owner

- The 11 back-edges recorded by item 251.
- The two item 272 tests rewritten in place.
- The AGENTS.md `CARGO_INCREMENTAL` conflict.
- Dependabot alert 25 (low).

## Hazards

- The shared target directory fills the disk during parallel `-it` runs. Prune only when no cargo holds the lock (`scripts/dev/prune-targets.py --keep 1`, then trim `target/debug/build/*` to the two newest entries); never delete build directories by date.
- The shared target can serve a stale rlib from a sibling checkout; rebuild before trusting a surprising failure.
- Three 255 wip commits (`fc517f7d5e`, `f8166c50d5`, `e7e7f30310`) and the 257 merge `e69d0feb05` lack trailing trailers; fixing them would need a force-push, so they stay.
