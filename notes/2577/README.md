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

## Re-check against #2243 (2026-12-09, `via2243/`)

#2243's memo paired a taint solve with symbols interned by another build of the same text, which gave `argc` the
`argv` taint ("numeric coercion" T100, the message this issue quotes). Six loop variants with taint sources
beside the issue's two `for` loops (`v1` `lassign $argv`, `v2` the #2243 `argv0` guard, `v3` `gets`/`split`, `v4`
the same inside a proc, `v5` eight `argv` words and two `gets`, `v6` `gets`/`lassign` in a proc):

- pre-fix (#2243 sources swapped back, fresh server 00:34:31Z): settled LSP 0 T100 in every run (v1–v4 three
  runs each, v5–v6 six runs each; v5/v6 run after the checkout made the binary older than the restored sources,
  so without `--require-fresh`); CLI 0 T100 (`red.log`).
- with #2243: settled LSP and CLI 0 T100 on v1–v4 (`green.log`).

The #2243 mechanism is the closest known cause of this message on a numeric loop counter, but no file here
reproduces the report with or without the fix. Still not reproduced; the reporter's workspace is needed.
