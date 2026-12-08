# #2577 — false T100 on a `for` condition

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Re-check (fresh rust 0f9271d8 + #2555 binaries: `tcl` 22:12:47Z, `tcl-lsp-server` 22:05:43Z)

`tcl_probe.py diag --require-fresh --show-suppressed` and `tcl_probe.py lsp --require-fresh --settle diagnostics`:

- `cross.tcl` (tainted `i` in another procedure and after the loop at top level): only T100/W101 at 3:10 on the
  real `eval $i`; no T100 on either loop condition.
- `top.tcl`, `argv.tcl` (tainted `i` reaching the loop's initialiser site): T101 on the tainted `puts` only.
- `sym1.tcl`, `sym2.tcl` (a tainted `$x` expr operand in another unit, to collide with `i`'s symbol through the
  #2243 memo): T100 only on the real `$x` operand.
- `sym3.tcl` (tainted argument to the loop's procedure): only W214.
- `inc1`–`inc4.tcl` (unterminated loops as typed in an editor): only the parse errors.

No variant reproduces the report. The hypothesis that the #2243 memo mismatch pairs another unit's taint with
`$i` is not shown by these files; re-check with the #2243 binary once it is built, then record the outcome.
