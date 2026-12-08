# #2382 — O101 folds a single-pass `for` condition to `{0}`

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Branch `claude/group10-2382` from `origin/rust` 79857da2.

## Baseline reproduction (fresh debug build of 79857da2, `target/debug/tcl` mtime 2026-12-08T21:05Z)

```
target/debug/tcl opt --dialect tcl9.0 --profile full exact.tcl
for {set i 0} {0} {incr i} { set r q }
puts $r
# optimised: 1 rewrite(s)
# O101  Fold constant expression
```

`proc.tcl` gives `proc p {} {for {set i 0} {0} {incr i} {set r q}; return $r}` and `puts q` (O101 + O103: the call fold hides the broken body). `proccomputed.tcl` calls the procedure through `$command`, so O103 cannot hide it.

Paired runs (`paired.sh`, stdout + first stderr line + exit status) against `~/.local/bin/tclsh{8.4,8.5,8.6,9.0,9.1}` = 8.4.20 8.5.19 8.6.18 9.0.5 9.1.0:

```
exact:        every release  orig=[q exit=0]  opt=[exit=1 can't read "r": no such variable]
proccomputed: every release  orig=[q exit=0]  opt=[exit=1 can't read "r": no such variable]
never:        every release  SAME (O112 removes the loop, keeps init)
```

Baseline LSP (`tcl_probe.py lsp diagnostics exact.tcl --settle`) publishes only W240 (that is #2384) and offers no code action at the condition, so `tcl opt` is the affected product surface.

## Cause

`lower_for` rotates a `for` that `for_runs_at_least_once` proves true at entry. The header becomes a synthetic always-true branch with no span, and the step block carries the real condition with the condition word's span. SCCP decides that latch test false after one pass. `fold_constant_branches` matched the branch by span and rewrote the word the entry test also evaluates.

## Fix (shared owner)

`ConditionOwner::true_at_entry` (cfg.rs) records the rotation proof in the existing condition-owner map, set in `lower_for` after the rotation decision. `fold_constant_branches` skips a false decision whose owner is `true_at_entry`. A true decision still folds (entry and latch agree). #2384 reads the same fact for W240. No new pass or scan.

## Tests

- `rust/tcl-cli/tests/value_transfers_cli.rs::opt_keeps_the_condition_of_a_for_that_runs_once`: `tcl opt --profile full` under tcl8.4–tcl9.1 for the exact program, the computed-call procedure and the #2384 program keeps `$i <`; latch-true control still folds to `{1}`; false-at-entry control still loses `puts never`; original vs optimised compared under every pinned tclsh. Red on baseline (`red.log`: `tcl8.4: for {set i 0} {0} {incr i} { set r q }`), green after (`green.log`, 41.7 s).
- `tcl-compiler` `optimiser::branch_folding::tests::a_false_test_after_the_step_of_a_rotated_for_keeps_its_word`: red with the guard disabled, green with it.

## Fixed build (target/debug/tcl mtime 2026-12-08T21:17:58Z)

`fixed-paired.log`: exact, proc, proccomputed, never and latchtrue all SAME on 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The exact output keeps `for {set i 0} {$i < 1} {incr i} { set r q }` with no rewrite.

## Gates and PR (head 6d8ed479, base rust 79857da2)

- `cargo test -p tcl-compiler`: 10522 passed, 0 failed (`/tmp/test-compiler-group10-2382.log`, 7m20s).
- `cargo test -p tcl-cli`: 349 passed, 0 failed (`/tmp/test-cli-group10-2382.log`, 14m56s).
- `make rust-check`: first run failed on `cargo fmt` in the new CLI test; formatted, amended, rerun exit 0 (10m44s).
- `make prep-pr`: exit 0 (4m31s), tree clean.
- The O101 KCS page lists the skip (folded into the product commit).
- PR https://github.com/bitwisecook/tcl-lsp/pull/2801 opened into rust; rust had moved to 0f9271d8 (codegen-only
  changes, no overlap), so CI checks the merge.

## Merged

- PR #2801 head 6d8ed479: Codex review clean (no findings); all eight required checks green (pr-gate, rust-tests,
  rust-tests-heavy, lsp-e2e, cargo-deny, test-ext, python, runtime-rust-tests; 32 success, 17 skipped, no
  failures); mergeable clean, no open threads. Merged by the group 10 agent on the owner's instruction
  ("manage PRs through feedback and merge") as 14ab98ca at 2026-12-08 23:52Z.
- `git merge-base --is-ancestor 6d8ed479 origin/rust` holds at 14ab98ca; issue #2382 closed (completed) 23:52:58Z.
