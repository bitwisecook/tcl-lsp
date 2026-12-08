# #2490 — braced `[expr {…}]` word compiled inline (group 3, 2026-12-08)

Branch `claude/beautiful-fermat-1r7ndj-2490` (worktree /home/user/wt2490), from origin/rust f4335bdd.

## Owners

- `CodegenCtx::try_emit_whole_cmd_subst_with_tokens_unstamped` (statements.rs): a
  whole-word `[expr {…}]` with one braced word now goes through the registry
  `InlineCodegenHookId::Expr` dispatcher instead of `emit_generic_cmd_subst`.
- `CodegenCtx::begin_nested_compiled_command` (mod.rs, new): C's `atCmdStart`
  rule. No marker where nothing has been emitted or the last instruction is a
  `startCommand` (its count grows), otherwise `begin_consumed_inline_command`
  (`InlineReplay`, replay text = bracket interior). Used by the new path and by
  `Statement::AssignExpr`, whose unconditional marker put a `startCommand` at
  pc 0 that tclsh never has.
- `CodegenCtx::emit_compiled_expr` (cmd_subst.rs, new): `TclCompileSyntaxError`
  for a static fold failure (`push msg; push opts; syntax`), stamped
  `ErrorOrigin::ConstantFold`, gated on `raises_folded_expr_errors()` and not a
  directly evaluated statement. Shared by value-position `expr`, `AssignExpr`,
  `ExprEval` and the catch-body dispatcher (which emitted it ungated before).

## Red (before the fix)

`cargo test -p tcl-cli --test expr_word_listing` on the branch with the codegen
change stashed — see regression-red.txt:

```
assertion `left == right` failed: b01 under tcl dis --dialect tcl8.5 against tclsh 8.5
  left: Some(["(0) push1 0", "(2) push1 1", "(4) push1 2", "(6) invokeStk1 2", "(8) invokeStk1 2", "(10) done"])
 right: Some(["(0) push1 0", "(2) startCommand +14 1", "(11) push1 1", "(13) loadScalar1 %v0", "(15) add", "(16) invokeStk1 2", "(18) done"])
```

`cargo test -p tcl-vm --test error_info_text_e2e` (codegen stashed):
`error_info_logs_a_folded_expr_failure_as_already_raised` FAILED (5 passed; 1 failed).

## Green

```
cargo test -q -p tcl-cli --test expr_word_listing        -> 1 passed
cargo test -q -p tcl-vm --test error_info_text_e2e       -> 6 passed
cargo test -q -p tcl-vm --test command_mutation_deopt_e2e -> 85 passed
```

Fixture bodies (`rust/tcl-cli/tests/fixtures/expr_word/bodies.tcl`) match
tclsh 8.5.19, 8.6.18, 9.0.5 instruction for instruction (pcs included):
`puts [expr {1+$x}]`, `puts [expr {1/0}]`, `lappend q [expr {$x*2}]`,
`foo $x [expr {$x-1}]`, `set y [expr {$x+1}]`, `puts [expr {$x}] [expr {$x+1}]`,
`set y [expr {1/0}]`. 9.1 is captured (`tclsh9.1.txt`) and joins the test once
#2542's widths are on rust.

## Runtime (stdout/stderr/exit vs tclsh 8.4-9.1)

- `r2490.tcl` (fold failures in puts/list/set/return/statement, errorInfo and
  `info errorstack`): before, 8.5-9.1 logged `while executing` and
  `INNER {invokeStk1 expr 1/0}`; after, identical to tclsh except
  `return [expr {1/0}]` (C129, pre-existing on every release incl. 8.4).
- `h2490.tcl`: `expr` rebound by an earlier word or a read trace in the same
  command; tclsh 8.5/9.0, base and new tclvm all `<><hijack>`, trace read once.
- `ei2490.tcl`: errorInfo for `puts [expr {1/0}]` and `set y [expr {1/0}]`,
  8.4 `while executing`, 8.5-9.1 `invoked from within` — now matched.

## Not in scope (recorded as findings)

- C128 statement `list`/`lindex` invoked generically (so `list [expr {1/0}]`,
  the issue's 2nd example, still differs in its outer command).
- C131 8.6+ compact pass (no markers in invoke-free bodies) not applied to procs.
- C132 unbraced `[expr $x+1]` word.
- C133 nested markers built from the outer text replay the outer command twice
  (marker-model.md).

## Gate fix-ups (first full tcl-compiler run: 10510 passed, 4 failed)

- `release_units::eight_four_*` (2): the new inline-`expr` word arm also
  fired on 8.4, which has no `startCommand` replay (8.4 revalidates only on
  entry). Gated the arm on `TclVersion::revalidates_running_bytecode()`; 8.4
  keeps its `expr` invoke. `eight_four_evaluates_an_eval_body_directly` now
  checks the 9.0 `puts` invoke (9.0 compiles `expr` inline, as tclsh does).
- `codegen::statements::tests::emit_assign_expr`: stale; at pc 0 C's
  `atCmdStart` emits no marker. Test now covers both pc 0 (none) and after
  a prior instruction (marker).
- `codegen_golden` re-blessed (4 goldens):
  - expr-fold-add, expr-fold-bit, expr-fold-subexpr (procs): leading
    `startCommand` dropped. Now identical to tclsh 8.5.19 and 8.6.18
    (checked with `tcl::unsupported::disassemble proc f`).
  - expr-add (top-level `set z [expr {$a + $b}]`): gains a `startCommand`
    after `push "z"`. Identical to tclsh 8.5.19. 8.6.18/9.1.0 strip it via
    the compact pass (C131), which rust does not run anywhere.

## Second gate run: tcl-vm 1750 passed, 3 failed

- `release_running_bytecode_e2e::running_bytecode_sees_a_command_table_change_as_its_release_does`
  (9.0, top level): `foreach i {1 2} {if {$i == 1} {r}; puts [expr {1+1}]}`
  printed `R` once; tclsh 9.0.5 prints `R R`. The replay at the new nested
  marker ends the top-level loop. The `set y [expr …]` form already fails
  this way on base bb9e91a8 (C138, VM). The new inline-word arm is now
  limited to procedure bodies (`is_proc`), where proc, eval-in-proc and the
  top-level case all match tclsh 9.0.5.
- `expanded_invoke_e2e` / `tcltest_load` (2): no pinned source tree in the
  worktree; linked `wt2490/tmp -> tcl-lsp/tmp` (git-ignored).
- `make rust-check`: rustfmt diff in expr_word_listing.rs; ran `cargo fmt`.
