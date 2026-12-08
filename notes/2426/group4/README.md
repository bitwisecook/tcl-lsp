# #2426 group 4: W123 consumers parse the rendered message

Scope taken here: the reproduced W123 gap. The repository-wide envelope in the issue body stays open as tech debt.

Base `origin/rust` d7c1f7b7, fresh debug server. Workspace `ws/` (with `.tcl-lsp.ini` enabling
`[features] crossFileResolution = true`):

```tcl
# lib.tcl
proc it {} { return 1 }
proc {it's ok} {} { return 2 }
# main.tcl
it's
{it's ok}
neverDefinedAnywhereAtAll
```

```bash
python3 .claude/skills/tcl-probe/tcl_probe.py lsp diagnostics ws/main.tcl --settle --also-open ws/lib.tcl --require-fresh
```

Baseline settled publish: one W123, at line0 2 (`neverDefinedAnywhereAtAll`). The W123 for `it's` (line0 0) is
missing: `w123_command_name` takes the text between the first two apostrophes of `Unknown command 'it's'`, gets
`it`, and the project tier finds the workspace proc `it`. Default settings (no ini) keep both W123s.

Oracle (`oracle.tcl`, oracle.log): 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 all print
`1 invalid command name "it's"`, `0 2`, `1 invalid command name "neverDefinedAnywhereAtAll"`.

Parsers of the message found: `tcl_lsp_core::cross_file_calls::w123_command_name` (project tier, server package
and auto-load refinement, server tests), `tcl_lsp_db::w123_command` (cross-file resolution, per-symbol demand) and
`analyser::diagnostics::var_command::extract_quoted_word` (interpolated head folding).

## Fix (claude/group4-2426, base d7c1f7b7)

The analyser's W123 producers attach a typed `DiagnosticSubject` (`UnresolvedCommand` / `UnresolvedMathFunction`) holding
the name as parsed. All three message parsers are deleted; the project tier, server package/auto-load refinement,
`tcl_lsp_db` resolution and interpolated-head folding read `subject`. Server tests that inspect published (wire)
diagnostics use a test-local `published_w123_name` because the wire form has no subject.

Red first on baseline (/home/user/tcl-lsp at d7c1f7b7, test applied then reverted):

    cargo test -p tcl-lsp-server --test e2e an_opted_in_project_tier_keeps_w123
    assertion `left == right` failed: [push] ... left: [2] right: [0, 2]

(red-e2e.log). First server suite run failed to compile: six server unit-test sites read `subject` on LSP
`Diagnostic`; fixed with the wire helper.

Suites in wt-2426 (one Cargo command at a time): tcl-compiler 10521 passed 6 ignored; tcl-lsp-core 3716 passed;
tcl-lsp-db 148 passed 5 ignored; tcl-lsp-server 2471 passed 6 ignored (new e2e ok).

Fresh probe (wt-2426 probe copy, binary /home/user/wt-2426/target/debug/tcl-lsp-server mtime 2026-12-08T19:23:23Z, stale false):

    python3 /home/user/wt-2426/.claude/skills/tcl-probe/tcl_probe.py lsp --json --require-fresh --settle --also-open lib.tcl diagnostics main.tcl

Settled: W123 at line0 0 col0 0-4 `it's` (1-based 1:1) and line0 2 `neverDefinedAnywhereAtAll` (1-based 3:1);
`{it's ok}` (line0 1) has none. Matches the oracle on all five releases (fixed-lsp.json).

Gates: first make rust-check failed on clippy::needless_borrow (`&cmd_name` now a `&str`) and an out-of-disk
condition; fixed the borrow, freed space, regenerated docs/generated/value-transfers.md (line-number drift only).
make rust-check exit 0, make prep-pr exit 0 (logs alongside).

Commit ef4210fb on claude/group4-2426, PR https://github.com/bitwisecook/tcl-lsp/pull/2793.

## Review, CI and merge (2026-12-08)

Exact head ef4210fb: CI completed success, Performance completed success; Codex review commit ef4210fb
has_any_findings false; no review or inline comments. rust had advanced: `git merge-tree` clean, no rust commit touched
the changed files, and no new use of the removed parsers. Merged by merge commit 79857da2567065b4a4d55b5212a55a2b36406f3f.

    git merge-base --is-ancestor ef4210fb origin/rust && echo "ef4210fb is in rust"   # ef4210fb is in rust
    gh api repos/bitwisecook/tcl-lsp/issues/2426 --jq '"\(.state) \(.state_reason)"'  # closed completed
