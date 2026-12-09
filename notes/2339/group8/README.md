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
