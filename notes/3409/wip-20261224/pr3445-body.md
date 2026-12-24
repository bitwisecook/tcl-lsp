## Summary

Addresses #3327 (closed after the merge is replayed): `tcl minify` could turn a script Tcl rejects into one it accepts, or into one that fails for another reason.

- An expression that does not parse keeps its text. `expr {1 . 5}` was written as `expr {1.5}`.
- `$a(b` with no `)` is no longer written `${a(b}`, which hid the missing parenthesis.

## Validation

- [x] I ran relevant tests/checks locally and listed the exact commands: `make rust-check`, `make prep-pr`, `cargo test -p tcl-lsp-core` (3,796 passed).
- The new test `invalid_input_stays_invalid` compares each error before and after on tclsh 8.4 to 9.1. Six invalid scripts also give the same message under jimsh 0.82; one names another line, because minifying joins lines.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [ ] Did this change alter a compiler fact contract? No.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HJF7a7bKRA1kFQWj9
