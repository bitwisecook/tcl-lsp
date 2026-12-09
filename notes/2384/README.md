# #2384 — W240 on a rotated `for` whose body runs once

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Reproduction (1-based line:col)

- `exact.tcl` (the issue): `for {set i 0} {$i < 3} {incr i} {set i 5}` draws W240 at 1:15 on `tcl diag` and the
  settled LSP; tclsh runs the body once (`puts $i` prints 6).
- `variants.tcl`: W240 at 1:15, 5:15, 6:15, 7:15, 8:15, 10:15, 13:23, 20:23 are false (each body runs once, through a
  plain write, `incr`, a nested `incr` substitution, a nested `foreach`, an `uplevel` write, `break`, `continue`);
  3:15 is the true one (first test false).
- tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0: `oracle.log`, all `6|3|101 51 6 5 101 101|6 0 6 6|`.

## Cause

`diagnostics/dataflow.rs` `header_fact` maps a false `Applied` branch decision on the branch bearing the condition's
span to `HeaderFact::Never`. A `for` proven true at entry is rotated, so that branch is the test after the step
(`ConditionOwner::true_at_entry`, #2382); a false decision there is one pass.

## Change (branch `claude/group10-2384`)

`HeaderFact::Once` for a false decision on a `true_at_entry` test; `LoopTerminationCandidate::resolve` draws neither
W240 nor W242 for it. Test `value_transfers_cli.rs::diag_reads_the_entry_test_of_a_rotated_for` (every release, with
the pinned tclsh output). W240 KCS, `cfg-construction.md`, regenerated `docs/generated/value-transfers.md` (line
shifts only).

## Red first (rust's `bounds_checks.rs` + `diagnostics/dataflow.rs` on the branch head)

`cargo test -p tcl-cli --test value_transfers_cli diag_reads_the_entry_test_of_a_rotated_for` → exit 101
(`red-test.log`); `tcl_probe.py diag --require-fresh --show-suppressed --enable W242` and `lsp --require-fresh --settle
diagnostics` on both files: W240 at every site above (`red-probes.log`).

## Green

Test passes (`green-test.log`); CLI `green-cli.log`: exact.tcl no W240, variants.tcl only 3:15; settled LSP
`green-lsp.log` (fresh server 01:50:17Z): exact.tcl 0 diagnostics, variants.tcl 3:15 I230 + W240 and the unrelated
8:34 S102.

Suites one at a time: `cargo test -p tcl-compiler` exit 0 (10526 passed, 6m21s); `cargo test -p tcl-cli` exit 0
(350 passed, 12m51s).

Gates on 2e0462ab: `make rust-check` exit 0 (5m29s), `make prep-pr` exit 0 (3m14s), clean tree.

PR [bitwisecook/tcl-lsp#2854](https://github.com/bitwisecook/tcl-lsp/pull/2854) from `claude/group10-2384` head
2e0462ab (on rust 14ab98ca).

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2854 head f4c5b0ed.
