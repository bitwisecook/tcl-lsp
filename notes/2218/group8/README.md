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

## Fix (PR #2864, head 0f3c994c, base rust cbf5aa4a)

- `command_binding.rs` binding walk: `statement_head_is_computed` marks a statement whose command word may name any command (`mark_computed_head_call`), as `apply_embedded_command_transition` does for `[$cmd]`. A word ending in a literal `::name` (`${ns}::setdef`) is excluded: it keeps the constant head fold (`tests/analyser.rs::const_cmd_subst_set_rhs`, 5 tests went red without the exclusion). Residual: such a head can reach an unknown `X::name` via the unknown handler (probe: `${ns}::nosuch x y` keeps O115 while `tc::nosuch x y` does not).
- Pre-change probes (tcl-2339): `[$obj cv a]` and `foo cv a` already removed O100 in an unrelated class; `$obj cv a` did not. `optimiser_codegen_residual.rs::an_unrelated_class_keeps_propagation_despite_a_classvar_helper_elsewhere` relied on that; rewritten to reach the component through `::Util create u` (constructor upvar 2); `my cv a` was not usable (it removes the unrelated class's O100 on the pre-change binary too).
- Red: `opt_keeps_the_nested_expr_a_computed_head_may_rebind`, tclsh8.4 `<[expr {$x * 2}]>` vs rewrite `<$x * 2>`, EXIT 101.
- `fix-optdiff.txt` (`--profile readability`): 55/55 MATCH; O115 only on the `c1_alone` control.
- `TCL_LSP_REQUIRE_TCLSH=all cargo test -p tcl-compiler --no-fail-fast`: 10527 passed 0 failed; `-p tcl-cli`: 352 passed 0 failed; `make rust-check` EXIT 0; `make prep-pr` EXIT 0.
