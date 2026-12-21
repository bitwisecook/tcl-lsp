# Chunk 10 handoff

## 2026-12-21 final release queue

All five Q10.6 PRs merged in order under Q10.2. Both local gates, all eight required checks and exact-head review passed for every PR. Each receipt uses products rebuilt from the actual merge and records the pinned Tcl versions, product hashes and results. The final tree was also compared with the earlier product archives.

| PR and scope | Reviewed head | Merge on `rust` | Clean replay and independent acceptance |
| --- | --- | --- | --- |
| [#3069](https://github.com/bitwisecook/tcl-lsp/pull/3069), #3040 / C241 | `76d99ca168dd9c210cc7797a1e510de95e3bf7d1` | `a38f84a5ea63ca92f5147d28bbe323de6332a6de` | Standalone without libtommath, doctests, ensemble reporter, Q00.20 procedure controls, Q00.26 representation and performance controls, and compiled loops. A00.58. [Receipt](../3040/merged-a38f84a5e/README.md) |
| [#3062](https://github.com/bitwisecook/tcl-lsp/pull/3062), #2349 | `eaa9ef972a000990233c761e3b1025a4fce88814` | `047cee64bf93a284fd691a14316c1e0d591dcfc9` | Legacy wrapper, variable-store errors, host-store refusal and fresh CLI probe. A00.59. [Receipt](../2349/merged-047cee64b/README.md) |
| [#3214](https://github.com/bitwisecook/tcl-lsp/pull/3214), #2269, #2275 and #3005 C71 | `8c2393034a7b1b3617d55a1c3e159fd493ea1390` | `34f97ae264243fe50ddecdd92a3791a015e67018` | Alias token identity, rename and retirement, safe-child clock, and C71 on both native runners and the matched WASM runtime. A00.61. [Receipt](../2275/merged-34f97ae26/README.md) |
| [#3219](https://github.com/bitwisecook/tcl-lsp/pull/3219), #2189 C82/C83/C87 | `29020dc1edce7765e45850e5469379a54d00aeed` | `7d04749226b19c743eaf851e9829be65e7490d5d` | Child bootstrap, version identity after re-pin, callback order and the three C88 retry controls. A00.62. [Receipt](../2189-c82/chunk-10/merged-7d0474922/README.md) |
| [#3220](https://github.com/bitwisecook/tcl-lsp/pull/3220), #3073 / C258 | `7c2d8e9ae21120c18a7b85016a9cf47b4119f67f` | `033572f50c298ed5e0fb90f63aa8b43221aa874e` | The three consecutive unwind attempts, idle cancellation, active recovery and legacy refusals. A00.63. [Receipt and cumulative replay](merged-033572f50/README.md) |

#3027 and #3029 were previously merged, replayed and closed. #3040, #2349, #2269, #2275 and #3073 are closed following their merged replays. The #2189 umbrella remains open for its other findings.

The remaining package parity work, including public standalone `package prefer` (C118), is recorded for #3002. The remaining interpreter and namespace work, including C72, TclVM safe-child clock (C121), and the agreed follow-ups for ensemble usage and compiler binding, is recorded for #3005. Each handoff links its controls and pin-specific baselines. [#3002 handoff](../3002/chunk-10/README.md) · [#3005 handoff](../3005/chunk-10/README.md)

The steward independently reran the exact C258 reporter on the three supported pins, confirmed the legacy transcript attribution, and accepted the five-PR runtime queue in A00.63. The steward owns the final RC build under the merge freeze.

## Historical checkpoints

The operator is restarting this chunk in another session. Product branches below are on `origin`. The handoff checked `rust` at `d2c967d87e4924da2dbe7a0afcb454593d37517d`. Recheck the whiteboard and merge the current `origin/rust` into each candidate before publishing a PR update. The whiteboard Q05.5 decision governs whether a later disjoint merge needs local gate repetition.

## Merged and replayed

- #3027 / C234 is closed. [PR #3050](https://github.com/bitwisecook/tcl-lsp/pull/3050) merged at `c9321c73125877939019e153060263adb752260f`. The clean replay matches 24 supported-release, 60 review and ten interpreter-tree event comparisons. The two older releases still refuse the option. [Receipt](../3027/merged/README.md)
- #3029 / C235 is closed. [PR #3054](https://github.com/bitwisecook/tcl-lsp/pull/3054) merged at `5fef6418a5dbaa343c64191c5fb7baa8a9b7028f`. The clean replay matches 38 of 40 product comparisons including all ten interpreter-tree cases. The two differences are existing Tcl 8.4 refusal wording. [Receipt](../3029/merged/README.md)
- Independent validation reproduced these counts and found additional gaps. The steward preserved both closures, assigned follow-up #3073 to this chunk for 2.2.8, and left #3074 in the unmarked pool. [Independent report](../release-2.2.8/validation/chunk-10/REPORT.md)

## Remaining release work

| Scope | Pushed head | Restart point |
| --- | --- | --- |
| #3040 / C241 | `codex/2.2.8-10-3040-review` at `743a1eb5d1b7d2fe00f80bd87a75d0b36effc47d` | The fresh standalone matches 15/15 comparisons after restoring empty `-subcommands`. Workspace and x509 Clippy finished. The rest of `make rust-check` was stopped under disk pressure and `make prep-pr` is pending. Run both gates on the review branch, then fast-forward [PR #3069](https://github.com/bitwisecook/tcl-lsp/pull/3069) from `77aad41659b21b60ac11478b0e8cd4b6ec1e50e3`. Reply to and resolve [the open thread](https://github.com/bitwisecook/tcl-lsp/pull/3069#discussion_r4952962306), then request renewed exact review. [Receipt](../3040/README.md#restoring-member-selection) |
| #2269 and #2275 | `codex/2.2.8-10-2269` at `a90ab30d14e5984e227eca054e49eb50bc92ef14` | Both local gates passed with 30 smoke tests. Correct the stale standalone alias-order expectation and rerun both gates and the final owner and product checks. Open one PR for the shared alias token owner after they pass. Its base predates disjoint `d2c967d87`; recheck the current base before opening. [Receipt](../2269/README.md) |
| #2349 | `codex/2.2.8-10-2349-review` at `7211ce52459b91272d766de19dd7749a4db4fe8f` | The confinement regression passes 23 embedding tests, nine regexp integrations and both pinned-shell checks. The Rust gate was stopped after its early checks and `make prep-pr` is pending. Run both gates on the review branch, then fast-forward [PR #3062](https://github.com/bitwisecook/tcl-lsp/pull/3062) from `4e1efea6798caff2a4286ac99735120b8b1deeec`. Reply to and resolve [the open thread](https://github.com/bitwisecook/tcl-lsp/pull/3062#discussion_r4952406207), then request renewed exact review. Include the confinement regression in the merged replay. [Receipt](../2349/README.md) |
| #2189 / C82, C83, C87 | `codex/2.2.8-10-2189` at `fabcb6cc4cc50f63cf1d593a884fde5d0c879550` | The earlier fresh candidate matched 60/60 pinned package comparisons, including the three C88 retry controls. All 439 shared tests passed after merging C234. The current Rust gate was stopped during workspace Clippy and prep-pr is pending. Run both gates and the full touched suites on the current code. Open one PR. Keep #2189 open after the three findings are verified because the parent issue tracks more work. [Receipt](../2189-c82/chunk-10/README.md) |
| #3073 / C258 | `codex/2.2.8-10-3073` at `04264262874f69260bff467df4e8080dd5130be6` | Fresh products match all 130 exact comparisons, with 20 known legacy refusals verified separately. Both local gates, the full touched suites and a fresh CLI probe remain pending. Open one PR after the gates. [Receipt](README.md) |

## Replay and coordination

- Use the repository's isolated build environment in every worktree. The reference shells are Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Build `tcl`, `tclvm` and standalone `run_script` from the actual candidate or merge before replay. Use `.claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed` with the built `tcl` path.
- TclVM and standalone share file and stdin controls under `rust/tcl-vm/tests/data/tclsh_parity`. The alias archive also has the five targeted cases in [`engine-reference/2269-2275`](../release-2.2.8/engine-reference/2269-2275). The package handoff uses the three `package` fixtures and all three [C88 retry controls](../2189-c88). C258's exact matrix uses the three `interp_cancel_idle_*` fixtures, the C234 original and review groups from the [independent runner](../release-2.2.8/validation/chunk-10/REPORT.md), the child event control and `cn12_running_unwind_recovers.tcl`.
- C241 uses the ordinary built-in dict ensemble agreed with chunk 07. The companion analyser issue C242 remains with chunk 07. Chunk 11 can reuse the pending TclVM invocation usage accessor for its array members when C241 lands. The method boundaries and replies are recorded in section 10 of the whiteboard. No unanswered coordination questions are pending for chunk 10.
- #3002 and #3005 remain post-RC handoffs with pinned controls and owner notes. [Package handoff](../3002/chunk-10/README.md) [Interpreter handoff](../3005/chunk-10/README.md)
- The former Cloud computer's Cargo targets and temporary build caches are disposable. All source and durable candidate receipts are on the work branches and this audit branch.

## Alias verification at handoff

The local gates passed on exact head `a90ab30d1`. [Rust gate](../2269/handoff/rust-check-a90ab30d1.txt) [Prep-pr](../2269/handoff/prep-pr-a90ab30d1.txt) [PR body draft](../2269/handoff/pr-body-draft.md)

On `a90ab30d1`, 2,004 workspace tests passed, including both WASM coroutine runs. The standalone suite passed 1,038 tests and failed `cmd_alias::tests::aliases_lists_every_alias`. The test expects `= store` from the old sorted table. The runtime and all five pinned C Tcl shells return `store =`. The standalone shell parity harness passed. The suite failure stopped the final fresh product matrix before it began. No PR has been opened. [Workspace suite](../2269/handoff/owner-workspace-a90ab30d1.txt) [Standalone suite](../2269/handoff/owner-standalone-a90ab30d1.txt) [Pinned result](../2269/handoff/alias-order-pinned.log)

## 2026-12-20 restart

Chunk 10 reclaimed its release work. The existing branches merged `rust` `fdeecbe76` and are pushed at `aef741581` (#3040 review), `2d50d3f08` (#2349 review), `db6235927` (#2269/#2275), `ac7476494` (#2189) and `31925b516` (#3073). The #2269 standalone ordering test now passes with the pinned C Tcl order. The whiteboard records the active gates.

## Current 2.2.8 queue

The current checkpoint uses `rust` `294af8a9d6db35e4033171b8db935f4b7c9775ea`. #3027 and #3029 are closed after clean merge replays. The 2.2.8 runtime merge order is #3040, #2349, #2269/#2275, #2189 C82/C83/C87, and #3073. The maintainer's VM-last order waits for the non-runtime release prerequisites to merge and replay or receive a recorded disposition. #3198 and #2953 have passed their clean replays. Check the board for the disposition of #2933 C231 (04) and #2994 C240 (06).

| Release scope | Remote PR or branch | Verification and remaining work |
| --- | --- | --- |
| #3040 / C241 | [#3069](https://github.com/bitwisecook/tcl-lsp/pull/3069) | Published `b2f5d83fab5244bc62906f5a72f933de12ea346f` at current base `294af8a9d`. Both gates, exact TclVM shell and standalone suites, and fresh products passed. All eight required checks and exact review passed, with all review threads resolved. Recheck the base at the eligible turn, then replay the actual merge. Include the two callback fixtures, the ordinary procedure scope and the Q10.11 mapped alias control. [Pinned and CI evidence](../3040/README.md#usage-during-mapped-script-evaluation) |
| #2349 | [#3062](https://github.com/bitwisecook/tcl-lsp/pull/3062) at `2d50d3f08f2da81d1613b79dd0806c3550423397` | Eight required checks and exact review passed. Sync at the eligible turn. The clean replay includes both legacy wrapper cases and `embed_api_e2e::regexp_and_regsub_keep_the_host_store_refusal`. [Receipt](../2349/README.md) |
| #2269 and #2275 | [#3214](https://github.com/bitwisecook/tcl-lsp/pull/3214) at `ccdd83d90b0fd7ad8d4e64fdc820cab54c502af3` | Eight required checks and exact review passed, including the standalone build without libtommath. Replay the 96 alias comparisons and the 12 standalone safe-child clock sessions. [Receipt](../2275/chunk-10.md#safe-child-clock-review) |
| #2189 / C82, C83, C87 | [#3219](https://github.com/bitwisecook/tcl-lsp/pull/3219) at `d6bbd9205cc8d5ee87664c2a8acf3c32a5caae0b` | Eight required checks and exact review passed. Replay the 72 pinned rows, all three archived C88 retry controls, and `cmd_oo_e2e::tcl_oo_package_and_version_vars`. Update only the three verified findings and leave the umbrella issue open. [Receipt](../2189-c82/chunk-10/README.md) |
| #3073 / C258 | [#3220](https://github.com/bitwisecook/tcl-lsp/pull/3220) at `6e3ebdce09d91949503d70c2cf6fd3a1e345c4e3` | All eight required checks and exact review passed. Resync at its final turn. Rebuild and replay the 130 exact comparisons and 20 recorded legacy refusals. [Receipt](published/README.md) |

Merge one PR at a time after the exact eight required checks and review, a current-base check, and the whiteboard release authority. Use a clean detached build of each actual merge for the pinned file and stdin comparisons in the issue receipt. Rebuild the CLI and prove freshness with the archived probe. Record the replay on the issue, update the audit JSON and run `python3 render-todo.py`, then record the commit and replay in section 10. Ask the steward for independent validation when the release queue clears. The current [local merge preview](published/runtime-order-294af8a9d-b2f5d83fa.txt) record conflict-free application in release order.

The #3002 and #3005 unmarked work is handed off after the RC. #3005 also has the steward-approved [TclVM compiler precision for reconfigured ensembles](../3005/chunk-10/dict-ensemble-compiler-binding.md) and [ordinary user-ensemble procedure usage](../3005/chunk-10/ordinary-ensemble-procedure-arity.md) follow-ups. The C241 merged replay retains the paired ordinary and built-in procedure control and records the known ordinary baseline.

A clean detached build of the local preview combined the five published runtime heads in release order. It passed 99 TclVM tests including TclOO, embedding confinement and both shell-parity checks. The standalone alias and interpreter suite and all its shell-parity fixtures passed 24 tests. The actual merged issue replays remain part of the release sequence. [Combined head](published/runtime-stack-head.log) [TclVM](published/runtime-stack-tclvm.log) [Standalone](published/runtime-stack-standalone.log)

### Clean replay commands

Use an isolated detached worktree for the actual merge commit and source `scripts/dev/agent-build-env.sh` there. Provision the pinned toolchain, Tcl references and the standalone runtime dependencies as described in `AGENTS.md`. The primary executables can be rebuilt with `cargo build --locked -p tcl-vm-cli --bin tclvm -p tcl-cli --bin tcl` and `cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script`. Save their hashes and full stdout, stderr and exit status. Run `tcl_probe.py diag` using the built CLI with `--require-fresh --show-suppressed` on the issue control.

- #3040 uses `builtin_dict_ensemble`, `dict_callback_usage`, `dict_reconfigured_callbacks` and `interp_cancel_inline_stack` from the shared shell vectors, plus the original [issue script](../3040/builtin-dict-ensemble.tcl). Keep [the ordinary procedure comparison](../3040/review/invocation-scope/ensemble-procedure-arity-control.tcl) and [the zero-fixed mapped alias comparison](../3040/review/alias-prefix/dict-mapped-zero-fixed-control.tcl). Current expected differences are the recorded Tcl 8.4 refusals and the two approved TclVM usage wording controls.
- #2349 uses `regexp_store_errors`, [the original probe](../2349/probe.tcl) and the host-store refusal test listed above.
- #2269 and #2275 use `alias_registration_tokens`, `child_alias_tokens`, [the five archived alias forms](../release-2.2.8/engine-reference/2269-2275), [the original child probe](../2275/probe.tcl) and [the standalone safe clock control](../2275/safe-clock-review/safe-clock-alias-result.tcl).
- #2189 uses `child_package_preference`, `package_loader_identity`, `package_unknown_delivery`, [the C88 retry controls](../2189-c88) and the TclOO bootstrap test listed above.
- #3073 uses `interp_cancel_idle_boundary`, `interp_cancel_idle_result`, `interp_cancel_idle_unwind`, the [original and validator controls](../release-2.2.8/validation/chunk-10/REPORT.md) and the C234 review fixtures checked in its [candidate receipt](README.md).

### Release hold at the final checkpoint

All five open runtime PRs have green required CI and exact review on the heads recorded above. The current base remains `294af8a9d`. The two non-runtime prerequisites are [#2933 C231](https://github.com/bitwisecook/tcl-lsp/issues/2933) and [#2994 C240](https://github.com/bitwisecook/tcl-lsp/issues/2994). Both were open and unassigned at the final check. Q10.9 awaits release disposition. Keep the order under Q10.6 and retain the clean merged replays and independent validation after the hold clears.
