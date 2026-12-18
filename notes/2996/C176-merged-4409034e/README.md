# #2996 C176: clean-build replay of PR #3150 at `rust` `4409034e`

The build is clean: target directory removed, then `tclvm` built at detached `4409034e`.

- **Witness** [c176.tcl](c176.tcl), 14 lines: `[list ${n}(z)]`, `[list $n\(z)]`, `x${n}(z)`, `"${n}(z)"`, `${a(z)}`, `$a($k)`, the proc-local forms, and the `variable isn't array` errors. `tclvm --tcl-version V` MATCHes tclsh V on 8.4, 8.5, 8.6, 9.0 and 9.1 ([witness.txt](witness.txt), with outputs in `c-*.txt` and `vm-*.txt`).
- **Regressions on the merge** ([tests.txt](tests.txt)): `tclsh_parity_e2e` (the new `variable_reference_words` vector, file and stdin, all five releases) and `top_level_e2e::a_braced_or_escaped_name_before_a_paren_is_not_an_element` (the `tclvm` binary) both pass.
- **The fix itself** is PR #2900 (`7c58ad17`, 2026-12-10): `emit_cmd_word` asks the shared `tcl_lexer::whole_var_ref`. #3150 adds only the regressions. Both are red with the pre-#2900 `split_array_ref` guard restored.
