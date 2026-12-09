# #2452 — W240–W242 read a literal bound and step only

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Change (branch `claude/group10-2452`, commit 6bb7a2a8 on rust ad097fb3; first drafted as aebf90aa on 0f9271d8)

`analyser/bounds_checks.rs`: the loop's bound and step are read as `PlanInteger`s — a literal, or a word the
lattice proves at the header (`plan_increment`, `parse_simple_for_cond`) — instead of literal text only, so a
proven `set n 10; for {set i 0} {$i < $n} {incr i $step} …` settles W240/W241/W242 as the literal form does.
Test `value_transfers_cli.rs::diag_reads_a_proven_loop_bound_and_step`; docs `sccp-core-analyses.md`,
`value-transfers-migration.md` row, W241 KCS.

## Evidence on 6bb7a2a8

- Red first: with `bounds_checks.rs` from rust, `cargo test -p tcl-cli --test value_transfers_cli
  diag_reads_a_proven_loop_bound_and_step` fails (`red.log`: only the literal loop reports W241, and `$n > $i`
  gets the W242 hint). With the change restored it passes (green log `/tmp/green-2452.log`).
- Fresh `tcl diag --json --show-suppressed --enable W242 w2452.tcl` (binary mtime 22:43:43Z, newer than every
  source): W241 at 1-based 1:28, 2:38, 3:38 (while) and 4:47 (for), each "counter $i starts at 0, moves by -1
  per step, and compares < 10 (never reached)"; one suppressed optimiser row, nothing else.
- Fresh settled LSP (`tcl-lsp-server` rebuilt 23:04:47Z): the same four W241 at 0-based 0:27, 1:37, 2:37, 3:46
  (`lsp-green.log`).
- `cargo test -p tcl-compiler` 10522 passed (6m42s), then `cargo test -p tcl-cli` 349 passed (12m50s), one at a
  time (`/tmp/test-tcl-*-group10-2452.log`).

## Gates and PR

- `make rust-check` first failed on `cargo fmt` (bounds_checks.rs wrapping), then on
  `cargo xtask value-transfers --check` (`docs/generated/value-transfers.md` stale: the four bounds_checks.rs
  waiver rows moved line); both fixed by amending the unpushed commit, no behaviour change. Third run passed
  (3m44s); `make prep-pr` passed (3m41s), clean tree. The four `_check-vsix-web-assets ... Error 1` lines in the
  log are the contract test's expected negatives (the same four appear in #2555's passing run).
- Pushed `claude/group10-2452` at b03ca033 (base rust ad097fb3); PR #2824 into rust.

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2824 head 933682fb.
