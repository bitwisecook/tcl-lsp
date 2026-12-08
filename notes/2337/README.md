# #2337 — nested structured command loses its value as an if arm's value

Owner: group 2 agent.

## Reproduction
`probe.tcl` against tclvm at rust f4335bdd2:
- 8.4: `{} 5 {} {} {} zero 5 {} {} {}` / `9 10`
- 8.6/9.0: `{} {} {} {} {} zero 5 {} {} {}` / `{} {}`
- C Tcl 8.4.20–9.1.0 all print `5 5 5 pos neg zero 5 6 0 8` / `9 10`.
runtime/rust already matches C (rtcmp, all five releases).

## Root cause (codegen, not analysis)
`preserve_value_join_result` (rust/tcl-compiler/src/codegen/emitter/generate.rs)
treats an arm block with no statements as an else-less false path and
pushes `""`. When the arm ends in an inlined if/switch/catch/eval, the block
that jumps to the outer join is the nested command's continuation
(`if_end_N`, `catch_end_N`, inline-block end). Its value was already popped
by the join prologue, catch epilogue or inline boundary. 8.4 differs because
switch and eval are not lowered inline there.

Same class: a loop that ends an arm (`if 1 {foreach …}` returned the loop
variable; `if {$x} {while 0 {}}; set z 1` unbalanced the stack), and
`catch … var` ending an arm (the peephole stripped the epilogue pop).

## Fix
Commit 60b450ab4d on claude/nested-arm-value-2337 (from rust f4335bdd2):
`continues_command_value` + `take_back_trailing_pop`, loop-end `""` handed to a
value join, and a `reverse; store` guard in `remove_trailing_pop`. `fix.patch`.

## Regression
`rust/tcl-vm/tests/data/tclsh_parity/nested_arm_value.{tcl,expect}`, covering
the probe plus the a5/a8/a9 cases, file and stdin, all five releases.
`red.log` shows it failing with the fix stashed; `green.log` shows it passing.

## Suites
- tcl-compiler: 10521 passed, 0 failed, 6 ignored.
- tcl-vm: 1748 passed (run by the investigating subagent, with the fix
  applied); the parity test was re-run after adding the vector.
