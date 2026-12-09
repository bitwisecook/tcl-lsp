Owner: group 2 agent.

## 2026-12-08 reproduction (worktree /home/user/wt-2310, from origin/rust a44291bb28)

- probe.tcl (21 cases); c-<rel>.txt = pinned tclsh; vm-before.txt = fresh tclvm vs C:
  8.4 differs on 13 cases (cmd/var/interp/literal subjects read as options, 8.4 last-mode-wins
  instead of DOUBLEOPT, 8.4 usage text); 8.5 differs on the usage text only.
- Root cause: shared `tcl_cmd_core::switch::parse_options_for_call` used the 8.5+ bounded scan
  (`i + 2 < objc`) and DOUBLEOPT on every release; C 8.4 Tcl_SwitchObjCmd scans `i < objc`, no
  duplicate check, usage "?switches? string pattern body ... ?default body?" (8.4 and 8.5).
- The issue's suspected owner (cfg_lower `subject_may_scan_as_option`) does not reach bytecode
  under 8.4: `flattens_switch` requires `release_compiles_switch != Some(false)` unless the build is
  an analysis build (`with_faithful_exceptions`). Verified: with only the tcl-cmd-core fix,
  tclvm matches C on all 21 cases x 5 releases. A trial widening of the CFG predicate broke two
  compiler tests that pin the analysis CFG shape; reverted (analysis is out of scope).
- Left for the analysis owner: the analysis CFG still flattens `switch [cmd] {a {...}}` under 8.4
  (cfg_lower.rs test `a_subject_a_release_may_read_as_an_option_stays_one_statement` pins it).
- Regression: rust/tcl-vm/tests/data/tclsh_parity/switch_option_scan.{tcl,expect};
  red.log (fails `switch_option_scan on V8_4 from File`), green.log. WASM runtime passes it.

## Merged rust after #2821 (2d61a40614)

- 2310 tcl-cmd-core exit 0 203 passed 0 failed
- 2310 tcl-vm exit 0 1752 passed 0 failed

## Ready (2026-12-09 12:22 UTC)

Head 2d61a40614: 32 checks success, 17 skipped, 0 failed. All required checks (pr-gate, rust-tests, rust-tests-heavy, lsp-e2e, cargo-deny, test-ext, python, runtime-rust-tests) pass. mergeable_state clean, 0 open threads, auto-merge off. Not merged: the user asked to pause before merging.

## Merged

Merged by bitwisecook at 2026-12-09T12:23:08Z, merge commit 5fd861c3ac. Head 2d61a40614 is an ancestor of origin/rust (`git merge-base --is-ancestor`). #2310 is closed as completed.
