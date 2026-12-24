## Summary

Addresses #3409, #3420 and #3426 (each is closed after the merge is replayed).

- **#3409** Jim's `$(…)` is an expression, and nothing read inside it. `tcl minify` now renames the variables and calls it holds; the analyser and the optimiser see its reads, writes and commands.
- **#3420** The registry was asked about Jim without a core, so every builtin Jim takes over from Tcl was unknown and its writes were missed: `set x 1; puts [set x 7]; puts $x` printed `1`. The profile now asks at two points, Jim and then Tcl 8.6, as the document context already did.
- Jim wrote those builtins again and some results differ (`concat abc {}` is `abc `). For Jim the optimiser uses what a builtin writes and does not compute what it returns. `expr` still folds, except a shift by 64 or more, which Jim takes modulo 64.
- **#3426** `$x ** 1` returns `x` as it is spelled, so it is no longer rewritten to `$x` or folded for a base like `0x10`. `expr` stays around a literal such as `010` that does not spell its own value. The parenthesised literal in the issue is not covered: the expression tree does not keep parentheses.

### Checked with jimsh 0.82

The pinned Jim is 0.84, which I could not install here.

- `$(…)` programs through `minify` and `opt`, 174 runs: 66 wrong before, none now.
- 926 whole programs through `opt`: 27 of the first 912 wrong before. 4 differ now: two are #3272, one prints the clock and one a jimsh stack trace.
- 17,778 builtin and `expr` calls through `opt`: 3,296 folded, none wrong.

## Validation

- [x] I ran relevant tests/checks locally and listed the exact commands: `make rust-check`, `make prep-pr`, `cargo test -p tcl-dialect -p tcl-registry -p tcl-compiler -p tcl-lsp-core -p tcl-spectcl`, `cargo test -p tcl-cli`. The CLI suite had one failure, the 8.4 NaN test that #3410 has since corrected.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract?
- [x] If yes, I updated the owning design doc under `docs/design/compiler/`: `value-evaluation.md`, *Target semantics*.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HJF7a7bKRA1kFQWj9
