# #2264 — group 7 replay on current rust (2026-12-08)

Owner: group 7 agent (session claude/cool-gauss-erld7c). Branch `g7-2264` (worktree /home/user/wt-2264) off
`origin/rust` 79857da25.

## Owner

Not the implicit result: `proc p {} { set y 5; set y; return ok }` loses `set y 5` the same way (middle.tcl).
`lower_set` (rust/tcl-compiler/src/lowering_hooks.rs) returns `make_call` with empty `reads` for any arity but two,
so the one-word getter reaches SSA with no use. The registry already declares the getter's role
(`set_arg_roles`: one argument is `VarRead`), and `lower_default` carries roles onto the call. The fix lets the
static, unexpanded one-word getter fall through to the generic lowering (`dispatch_lowering_hook` returns `None`),
as the archived candidate (patches/2264/candidate.patch, base 559c1d2a7) did. Nested `[set y]`, `a(x)` getters,
`::ns::v`, `incr`, `append` and `lindex $y` were already fine on baseline.

## Baseline (origin/rust 79857da25)

`pair.py --tcl bin/tcl-ci-base-2262 *.tcl` (baseline-79857da2.txt): 25 DIFF rows — exact, middle, braced
(`set {$x}`), rooted (`::set y`) and nested-if on all five releases; original prints `5`/`ok`, rewrite raises
`can't read "y": no such variable`. CLI `tcl diag --json` (probe-diag-base.txt): W211 at 1:17 (1-based) on each.
`proc p {} { set missing }` has no W210 although every tclsh raises. Settled LSP on exact.tcl: W211 1:17 / 0:16.

## Regression first

`cargo test -p tcl-cli --test value_transfers_cli opt_keeps_the_store_a_one_word_set_reads` with the fix reverted:
```
assertion `left == right` failed: tclsh8.4:
proc p {} { set y 5; set y }
---
proc p {} { ; set y }
  left: Some((true, "5\n"))
 right: Some((false, ""))
```
Passes with the fix (82.6 s). `one_word_set_carries_the_registry_read` (lowering unit) and the LSP e2e
`a_one_word_set_uses_the_store_it_reads` pass.

## Fixed build

`pair.py --tcl bin/tcl-2264 --show *.tcl` (fixed.txt): 55/55 SAME on 8.4–9.1 (stdout, stderr, exit, sourced
code/result). Settled LSP (probe-lsp-fixed.txt, `--require-fresh`): exact.tcl 0 diagnostics; ctl-unused keeps
W211 1:17; ctl-missing now W210 1:13 / 0:12 ("Variable 'missing' is read before it is set").
