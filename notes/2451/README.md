# #2451 — W102 narrows a proven `subst` switch only when `subst` is a statement

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs). Research on the same fresh binary as notes/2427.

## Reproduction (`i2451.tcl`, `--dialect tcl8.6`, 1-based)

- Narrowed (correct): 1:47 statement `subst $opt $x`; 5:42 literal `set r [subst -novariables $t]`.
- Not narrowed (wrong): 2:54 `set r [subst $opt $x]`, 3:55 `return [subst $opt $t]`, 4:53 `puts [subst $opt $t]`.
- `i2451_more.tcl`: branch condition 1:52 and doubly nested 2:69, also not narrowed.
- 6:38, where the switch is a parameter, is not narrowed, which is correct.
- `i2451_runtime.tcl` on tclsh 8.4.20–9.1.0: `CMD $::v` for statement, `set` and `return` forms.

## Cause

`LatticeDriver::template_plans_in` (value_transfer.rs ~2256–2326) builds plans only for statement-level
`Statement::Call`. `emit_w102_template_plans` (security.rs) replaces the walk's W102 only where a plan exists. The SSA
already reads the proven version at the host (`assign-value r = [subst $opt $x]` uses `opt#1=const('-novariables')`).

## Planned fix

Build plans for lifted calls in statement words and terminators too, read at the host's uses minus
`written_before`, the rule `proven_substituted_word_value` already uses.
