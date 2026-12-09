# #2218 — group 8

Binary: `claude/adoring-planck-olsw6e-2386` debug `tcl` (rust 19214ec9 + #2386; command trust untouched there).
`python3 optdiff.py --tcl tcl-2386 --profile readability r*.tcl` → `base-optdiff.txt`.

The issue's own file (`r1`: `proc g {cmd} { $cmd }`, never called) and its top-level/`{*}` variants (`r2_top`, `r3_expand`)
still get O115 but print the same: nothing in the file runs the dynamic head. In-file programs whose computed head
does run `rename` change output under O115:

| program | shape | base |
|---|---|---|
| r4_expand_called | `proc g {cmd} {{*}$cmd}; g {rename ::expr ::realexpr}; g {rename ::shadow ::expr}` | DIFF 8.5–9.1 (`<[expr {$x * 2}]>` → `<$x * 2>`); 8.4 both parse-error |
| r5_top_expand | `set c {rename ::expr ::realexpr}; {*}$c` at top level | DIFF 8.5–9.1 |
| r7_list_head | `proc g {a b c} {$a $b $c}; g rename ::expr ::realexpr` | DIFF ×5 |
| r6_param_head | `g rebind`, `rebind` renames via `uplevel #0 [list rename …]` (control) | MATCH, no O115 |

O115's gate is `ModuleCommandMutations::trusts("expr")` (`!dynamic && observed_binding_is_the_builtin`). The IR for
`{*}$c` is `call ${c}`, a computed head, which `advance_source_order_for_command` marks as a computed-head call; the
module trust still says `expr` is trusted. To trace with a build.
