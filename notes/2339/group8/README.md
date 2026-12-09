# #2339 — group 8

Binary: `claude/adoring-planck-olsw6e-2386` debug `tcl` (rust 19214ec9 + #2386; the assignment path is untouched there).
`python3 optdiff.py --tcl tcl-2386 t*.tcl` → `base-optdiff.txt` (tclsh 8.4.20/8.5.19/8.6.18/9.0.5/9.1.0).

| program | shape | base |
|---|---|---|
| t1_issue | `set a([incr i]) 5` then `if {$i == 0}` | DIFF ×5 (`nonzero` → `zero`, O112/O103) |
| t2_counter | `set a([incr i]) 5; return $i` | DIFF ×5 (1 → 0) |
| t4_expr | target with an `expr` value (AssignExpr) | DIFF ×5 |
| t6_top | top level, `puts $i` | DIFF ×5 (O102 forwards 0) |
| t8_quoted | `set "a([incr i])" 5` | DIFF ×5 |
| t9_nested | `set a([string length [incr i]]) 5` | DIFF ×5 |
| t10_dead | target store later overwritten (`set a(x) 1`) | DIFF ×5 |
| t3_both | `set a([incr i]) [incr j]` (value word also writes) | MATCH |
| t5_incr | `incr a([incr i])` | MATCH |
| t7_braced | `set {a([incr i])} 5` (control: literal, never runs) | MATCH |
| t11_value | `set x [incr i]` (control: value word) | MATCH |

Cause: `ir_helpers::evaluated_command_substitution_surfaces` reads an assignment's value word for `[…]` but never its
target word, so `set a([incr i]) 5` gets no `<word-effects>` definition of `i` (explorer: `assign-const a([incr i]) = 5`
with no word effects; `set x [incr i]` has one). SCCP keeps `i` = 0 past the store.

## Fix (PR #2856, head 142f9e6a, base rust 709c27f2)

- `ir_helpers::evaluated_command_substitution_surfaces` reads an unbraced assignment target word (`AssignConst`/`AssignExpr`/`AssignValue`/`Incr`).
- `LatticeDriver::evaluate_embedded` declines a host whose target word runs a command: the pair evaluation runs only the value word, and with only the first change t4_expr still gave `return 0` (tclsh 1); explorer showed `<word-effects>` defs `{'i': 'const(0)'}` for the AssignExpr host.
- Red: `opt_keeps_what_an_assignment_target_word_writes`, tclsh8.4 `nonzero` vs rewrite `zero`, EXIT 101 (rust 709c27f2).
- Green: the same test ok (68s). `fix-optdiff.txt`: 55/55 MATCH (base 35 DIFF).
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`: 10527 passed, 0 failed, EXIT 0.
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-cli --no-fail-fast`: 351 passed, 0 failed, EXIT 0.
- `make rust-check` EXIT 0; `make prep-pr` EXIT 0.
