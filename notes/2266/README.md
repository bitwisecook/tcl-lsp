# #2266

Owner: group 5 agent (session_017u5g3Ljym8t9hiMyNJaeMa), claimed 2026-12-08.
Status: other chat.

## Log

- 2026-12-08: claimed. GitHub: open, no assignee, no open PR naming the issue. origin/rust d7c1f7b7.
- Prior work: d764f7b497 (origin/work only, parent 74d739f3c5, not an ancestor of rust) added a tcl-mcp unit test
  that rewrites the note under TCL_MCP_BLESS. Not reused: the brief asks for an existing xtask gate, and that
  table copied the long agent-facing descriptions into a user KCS note. patches/2266/* is the same design.
- Design: extend `cargo xtask gen-ai-diagnostics` (already the MCP/AI catalogue gate, in `make xtask-check` /
  `rust-check`). tcl-mcp is a bin-only crate, so the gate parses `const TOOLS: &[ToolDef]` in
  rust/tcl-mcp/src/tools.rs with syn, resolving names and parameter tuples through module-level consts; any
  other shape is an error. The note's table gains an Arguments column (`*` = required) checked per tool;
  descriptions stay authored.
- Catalogue cross-check: live `tools/list` from target/debug/tcl-mcp (stdio JSON-RPC, protocol 2025-06-18)
  returns 50 tools; names and argument lists equal the syn-parsed catalogue (live-tools-list.tsv).
- RED (watched first), note unchanged on d7c1f7b7:
  `source scripts/dev/agent-build-env.sh && cargo xtask gen-ai-diagnostics --check` → exit=1, header lacks
  Arguments, 25 rows missing (incl. spectcl_check, spectcl_expand, index_status), 25 rows with no arguments
  (red-gate-unchanged-note.log).
- GREEN after the note edit: same command → `OK: MCP/AI diagnostic catalogues, prompt files and the MCP KCS
  tool table are in sync.` exit=0.
- Issue scenario: temporarily prepending `TIER` to spectcl_expand's params → exit=1,
  "`spectcl_expand` lists arguments `source`*; the catalogue declares `tier`, `source`*"
  (red-gate-added-argument.log); tools.rs restored byte-identical.
- `cargo test -p xtask` → test result: ok. 281 passed; 0 failed.
- Review (sonnet subagent, read-only): no blocking issues. Its one gap, a `required` name that no param declares,
  is now an error, with a test.
- Final tree: `cargo xtask gen-ai-diagnostics --check` → OK; `cargo test -p xtask` → 281 passed, 0 failed;
  `make rust-check` → exit 0 (kcs-index-links: "KCS docs checks passed."); `make prep-pr` → exit 0.
- Also: README's MCP table lacked only `index_status` (comm against tools/list); row added.
- Commit 8cf9afcff0 on claude/brave-hopper-1mrlpy; PR https://github.com/bitwisecook/tcl-lsp/pull/2783 into rust
  (head 8cf9afcff0ebe796611899c7a0b150df60390aaf). Awaiting exact-head CI and review.
- Exact-head review/CI (8cf9afcff0): Codex review completed, no findings; no human reviews or review comments.
  Check runs: 33 success, 16 skipped, 0 failure (pr-gate, rust-check, rust-tests, 5 shards, heavy, doctest,
  runtime-rust-tests all success). PR mergeable_state clean, not merged. Merge awaits the owner; then verify
  rust ancestry and issue closure.
- Merged on the owner's instruction ("merge it"): PUT pulls/2783/merge (merge_method=merge, sha pinned to
  8cf9afcff0) → merged, merge commit 5a278cdc77. `git merge-base --is-ancestor 8cf9afcff0 origin/rust` → true
  (rust 5a278cdc77). Issue #2266: closed, completed, labels documentation,mcp.
