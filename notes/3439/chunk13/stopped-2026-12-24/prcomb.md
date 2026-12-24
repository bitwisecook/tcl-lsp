## Summary

Seven issues, all in how TclVM compiles and runs words. Each has its own regression test in `rust/tcl-vm-cli/tests/top_level_e2e.rs`.

- **#3332**: a `$` that starts no variable is text, so a `"` after it inside a bare word (`x"$"`) no longer opens a quoted word and swallows the text up to the next `"`. The fix is in the lexer, so every tool reads these words correctly.
- **#3353**: a word of a nested command is read to the end of its variable reference, so a blank in an array key (`$a(x y)`) or a braced name (`${o p}`) no longer splits it. The end comes from `tcl_lexer::var_ref_extent`.
- Found in review and fixed here: the check for several commands in one `[…]` took a quote or a brace inside a word for a group, which hid a `;` after it. Both group only at the start of a word.
- **#3376**: a backslash escape after a bare `$` (`$\{a`, `"$\t"`) is decoded in every position of a word.
- **#3377**: `[id a][id b]` inside a nested command is not taken for one pair of brackets, and a command run from a `catch` body keeps the last `}` of a word such as `a${name}`.
- **#3378**: the subject of an exact `switch` is substituted as a word. `switch -- $a($i) {…}` compared the text `$a($i)` and ran `default`, whether or not the element was set.
- **#3379**: a completion raised in a `[…]` leaves the word, expression or array index around it whole. `set r x[return -code error m]y` raises, and `set r x[throw {C 8} m]y` keeps its `errorCode`. `TclError` carries the completion's return options.
- **#3387**: `expr $e` and `if $e` substitute the index of an element in text read at run time, such as `$a($i)`.

An independent review found four older faults in the same code, fixed here:

- `switch -- [incr n] 5 {…} 2 {…}`, with a word for each pattern, evaluated its subject once per arm and could run the wrong one. It now compiles to a jump table, as the form with one arm list does.
- A `switch` with only `default` never evaluated its subject, so its errors and side effects were lost. The analysis did not see the read either, and gave a false W220.
- `$b($a(x))` was not substituted.
- A command that ends in `a${name}` lost its `}` in `errorInfo`, and when it was replayed because a builtin had been renamed.

Refs #3332, #3353, #3376, #3377, #3378, #3379 and #3387. The issues are closed after the merged replay. Left for later: #3395 and #3396.

Differences from tclsh that are left:

- On 8.4 and 8.5, a `break` in a quoted operand or an index of an expression read at run time leaves the loop; tclsh raises an error.
- On 8.5, `return -code break` in an index inside `subst`.
- On 8.4, an error inside such an index adds one frame to `errorInfo`.

## Validation

- [x] I ran relevant tests/checks locally and listed the exact commands.
  - `cargo test -p tcl-syntax -p tcl-lexer -p tcl-compiler -p tcl-vm -p tcl-vm-cli --no-fail-fast`
  - `make rust-check`
  - `make prep-pr`
  - The new tests in `rust/tcl-vm-cli/tests/top_level_e2e.rs` take their expected output from the pinned tclsh of each release.
  - `tcl diag` over a corpus (77 files that hold a `$` before a `"`, and 891 others) gives the same diagnostics as before the lexer change.
  - A matrix of 120 programs on Tcl 8.4, 8.5, 8.6, 9.0 and 9.1 (600 runs) matches tclsh with no difference.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [ ] Did this change alter a compiler fact contract? No.
- [ ] If yes, I updated the owning design doc under `docs/design/compiler/` or
      `docs/design/contracts/`. Not applicable.
- [ ] If I added or changed a diagnostic or optimisation code, I updated its
      page under `docs/kcs/codes/` and linked it from `docs/kcs/codes/README.md`. Not applicable.
- [ ] If I added a design doc, I linked it from `docs/design/README.md`
      (`cargo xtask kcs-index-links` enforces this). Not applicable.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3K2si23sFA7Roz5V2W
