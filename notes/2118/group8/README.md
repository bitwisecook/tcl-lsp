# #2118 — group 8 (C18, C19)

Repros: `c18.tcl` (non-tail self-call after `[` + line break), `c19.tcl` (quoted multi-line literal in the tail call), `c19b.tcl` (braced multi-line literal).

- Base (`base-optdiff.txt`, binary rust 709c27f2+#2339, `--profile full`): C18 gets O122 on 8.5–9.1 (outputs match); C19/C19b DIFF 8.5–9.1 (`second` gains four spaces).
- Fix (`fix-optdiff.txt`): 15/15 MATCH; C18 gets only O121 (8.6+); C19 still O122.

## Fix (PR #2866, head 4a9bde88, base rust 248d78d2)

- `count_bracket_self_calls` reads through `ir_helpers::command_substitutions_in_surfaces_with_replay`; conditions and a bare `expr` through `expression_command_substitutions_with_replay` (the text walk keeps a braced word literal: the first full run had 3 O122 tests red until this).
- `emit_loop_conversion` keeps the body bytes; the loop opens on the `proc` line (`proc f {n} {while {1} {…}}`). `samples/optimiser/profile_{full,aggressive}.tcl` regenerated.
- Red: `opt_loops_only_a_tail_recursive_body_and_keeps_its_literals` (line-break shape converted to `while {1}`), EXIT 101.
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`: 10528 passed 0 failed; `-p tcl-cli`: 354 passed 0 failed; `make rust-check` EXIT 0; `make prep-pr` EXIT 0.
