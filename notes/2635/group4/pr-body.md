## Summary

Fixes #2635.

- Extract into variable always proposed `result`. When the file already used `result`, the inserted `set result ...` overwrote it. On every pinned release the program then printed `3\n3` instead of `3\nold`.
- The generated name now skips whole-word spellings already in the source and takes the next free `_N` suffix (`result_2`, `result_3`, ...). Substring matches such as `results` or `length` no longer count as collisions. The suffix search is bounded by the number of suffixes in use.
- An explicitly qualified name (`::a::b`) is declined rather than renamed, so its identity is kept.
- The KCS page for the refactor describes the new naming.

## Validation

- [x] Red first through the LSP: `test_extract_variable_keeps_an_existing_result_variable_2635` fails on the `rust` baseline (d7c1f7b7) with `set result [string length abc]`.
- [x] Fresh settled probe (`tcl_probe.py lsp --require-fresh`, worktree binary): the action is `Extract into variable '$result_2'` and produces `set result old\nset result_2 [string length abc]\nputs $result_2\nputs $result\n`. Selection range 0-based (1,5)-(1,24).
- [x] The edited program matches the original (stdout, stderr and exit status) on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The baseline edit mismatched on all five.
- [x] `cargo test -p tcl-lsp-core` (3717 passed), `cargo test -p tcl-lsp-server` (2471 passed, 6 ignored), `cargo test -p tcl-mcp` (123 passed)
- [x] `make rust-check` and `make prep-pr`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No.
- [x] No design doc change needed.
- [x] No diagnostic or optimisation codes were added or changed.
- [x] No new design doc.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HVCSLSGSK2VhNX9ug
