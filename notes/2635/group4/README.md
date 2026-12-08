# #2635 group 4: extract variable overwrites an existing `result`

Base: `origin/rust` d7c1f7b7, debug build in /home/user/tcl-lsp (`cargo build -p tcl-cli -p tcl-lsp-server`).

## Reproduction (fresh LSP, 0-based)

```bash
python3 .claude/skills/tcl-probe/tcl_probe.py lsp code-action repro.tcl --at '[string length abc]' --select \
    --apply 'Extract into variable' --language-id tcl8.6 --require-fresh --json > base-lsp.json
```

Request range0 1:5–1:24. Binary `target/debug/tcl-lsp-server` mtime 2026-12-08T17:39:09Z, fresh. Action
`Extract into variable '$result'`, status APPLIED. Transformed source:

```tcl
set result old
set result [string length abc]
puts $result
puts $result
```

`cmp.sh repro.tcl base-transformed.tcl` (stdout, stderr and exit compared per release): see base-cmp.txt.
All five pinned releases (8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0) print `3`/`old` for the original and `3`/`3`
after the edit.

## Fix and PR (2026-12-08)

Commit a55ec019 on claude/group4-2635 (base d7c1f7b7), PR https://github.com/bitwisecook/tcl-lsp/pull/2785.

Fresh probe (worktree probe copy, binary /home/user/wt-2635/target/debug/tcl-lsp-server mtime 2026-12-08T18:12:58Z, stale false):

    python3 /home/user/wt-2635/.claude/skills/tcl-probe/tcl_probe.py lsp --json --require-fresh --settle diagnostics repro.tcl   # exit 0
    python3 /home/user/wt-2635/.claude/skills/tcl-probe/tcl_probe.py lsp --json --require-fresh --at "[string length abc]" --select --apply "Extract into variable" code-action repro.tcl

Selection 0-based (1,5)-(1,24). Action `Extract into variable '$result_2'`, transformed:

    set result old
    set result_2 [string length abc]
    puts $result_2
    puts $result

cmp.sh: MATCH on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 (fixed-cmp.txt); baseline mismatched on all five (base-cmp.txt).

Suites (one Cargo command at a time, CARGO_TARGET_DIR=/home/user/wt-2635/target):
cargo test -p tcl-lsp-core 3717 passed; -p tcl-lsp-server 2471 passed 6 ignored; -p tcl-mcp 123 passed.
make rust-check first failed on clippy::maybe_infinite_iter for `(2..).find(...)`; bounded to `2..=used.len()+2` (pigeonhole), core rerun 3717 passed; make rust-check exit 0; make prep-pr exit 0 (logs alongside).

## Review and CI at exact head a55ec019 (2026-12-08)

    gh api repos/bitwisecook/tcl-lsp/actions/runs?head_sha=a55ec019d8da195c775c57b6861f6cdb0dc4f29b --jq '.workflow_runs[]|"\(.name) \(.status) \(.conclusion)"'
    CI completed success
    Performance completed success

49 check runs: 32 success, 17 skipped, 0 pending. Codex code review at a55ec01: completed, has_any_findings false. No inline or issue comments. Not merged yet; ancestry in rust and issue closure still to verify after merge.

## Merged (2026-12-08)

PR #2785 merged by merge commit 22e1d7071c91a9e760f0084c0b4ba1b17fcd0add after mergeable_state clean
(rust had advanced; `git merge-tree` clean and no rust commit touched the changed files).

    git merge-base --is-ancestor a55ec019 origin/rust && echo "a55ec019 is in rust"   # a55ec019 is in rust
    gh api repos/bitwisecook/tcl-lsp/issues/2635 --jq '"\(.state) \(.state_reason)"'  # closed completed
