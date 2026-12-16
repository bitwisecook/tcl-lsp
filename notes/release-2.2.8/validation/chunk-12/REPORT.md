# Validation of chunk 12 (#2177 / PR #3049, C55 / #2127)

Verdict: PASS (scoped, see "Unverified").

## Checks
| Check | Engine | Tcl | Expected (tclsh) | Observed |
|---|---|---|---|---|
| PR #3049 merged | GitHub | - | merged into `rust` at b5e92b19 | merged=true, base rust, merge_commit_sha=b5e92b192f2f1cba8001550f5f19ce4aa6bc09ca |
| #2177 closed | GitHub | - | closed | closed 2026-12-16T15:52:32Z |
| /home/user/rc HEAD contains b5e92b19 | git | - | ancestor | HEAD 3cc1251d, `merge-base --is-ancestor` true |
| findings.json C22, C58, C63, C64 | audit | - | verified complete | all four "verified complete" (github_issue 2177); status.json 2177 "verified complete" |
| 6 archived issue scripts (reported-character-indices, c22-regexp-start, c22-regsub-start, c58-full-range, c64-past-end, case) + parity vector character_command_offsets.tcl + c63-captures.tcl | tclvm, standalone | 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | stdout/stderr/status identical (case.tcl on 9.x: error identity "invalid command name" + status 1 + empty stdout, as chunk 12's own rule) | 80/80 match |
| optimiser-offset.tcl (`tcl opt` dialect `tcl` and `tclX.Y`, rewritten script run on tclsh) | tcl opt | same 5 | same output as original | 10/10 match |
| My control 1: regexp/regsub -start past-end, negative, end, end+1, end-1 | tclvm, standalone | same 5 | 8.4/8.5: end* rejected "expected integer", 9.0: end=4 3, end+1=5 4, end-1=3 2; past-end -start 10 -> `10 9`, regsub leaves abcd | 10/10 match (8.4 vs 9.0 differ as oracle says) |
| My control 2: string compare/equal literal vs `string range abc 0 end` | tclvm, standalone | same 5 | eq 1, cmp 0 | 10/10 match |
| My control 3: string repeat (normal, 0, -1, huge, 99999999999999999999) | tclvm, standalone | same 5 | catchable errors | 10/10 match |
| C55 compiled-repeat.tcl (direct vs proc, counts 3 -1 1x 09 1e11 99999999999999999999 18446744069414584321), 2 GiB RLIMIT_AS, no core | tclvm, standalone | same 5 | stdout/status identical | 10/10 match (compiled-repeat only; the repeat control above adds 10). Includes 9.1 `string size overflow ... {TCL MEMORY}` and 8.4 "integer value too large" - both Rust engines return the same catchable errors |

Total: 120 runtime/optimiser comparisons (summary.txt: MISMATCH 0) plus 20 C55 comparisons (c55.jsonl, 20/20) with zero mismatches.

## Unverified / differences from the claim
- Pinned Tcl 9.0.4 and 9.1b0 are absent (~/.local/bin has 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0). I covered five builds, not seven, so the "112 comparisons across seven builds" figure was not reproduced as such. Chunk 12 stored 126 lines in merge-replay.jsonl.
- C55 claim of "documented native aborts" on 8.4/9.x for overflow cases: not seen; tclsh returned errors under the 2 GiB cap and both engines matched. The hand-assembled STR_REPEAT budget test (budget-replay.rs) was not re-run (needs a cargo test run).
- Not run: tcl_probe.py diag five-dialect probe; standalone 6 "held-double" words.tcl differences noted by chunk 12.
- C54 (#3004) and C206 (#2997): findings.json says "verified complete", but status.json status for 2997 and 3004 is "investigating" - an audit-bookkeeping inconsistency. Not replayed.
- #2127 comment 7774376987 is at `32922c361`, before the merge; my replay used the merged tree.
- Build note: tclvm and run_script were not present, so I built `cargo build --locked -p tcl-vm-cli` (60s) and the run_script example. The first standalone build lacked TCL_TOMMATH_DIR, so `for` was undefined (5 spurious mismatches). Rebuilt with TCL_TOMMATH_DIR=/home/user/tcl-lsp/tmp/tcl9.0.5/libtommath (documented in chunk-12 README) and all matched. Builds wrote to /home/user/rc/target only.

## Commands
```
cd /home/user/rc; source scripts/dev/agent-build-env.sh
cargo build --locked -p tcl-vm-cli
TCL_TOMMATH_DIR=/home/user/tcl-lsp/tmp/tcl9.0.5/libtommath cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
cd /tmp/claude-0/s/252694261972/scratchpad/validate-12
python3 run.py > results.jsonl 2> summary.txt   # engines: target/debug/tclvm, target/debug/examples/run_script --tcl-version REL file
python3 c55.py > c55.jsonl
gh api repos/bitwisecook/tcl-lsp/pulls/3049 --jq '{state,merged,merge_commit_sha}'
gh api repos/bitwisecook/tcl-lsp/issues/2177 --jq '{state,closed_at}'
```
Fixtures: run.py, c55.py, ctl-1-regexp-start-pastend.tcl, ctl-2-compare.tcl, ctl-3-repeat.tcl, results.jsonl, c55.jsonl in this directory.
