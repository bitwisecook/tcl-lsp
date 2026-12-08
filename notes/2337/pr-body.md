## Summary

- Fixes #2337. When an `if` or `switch` arm ended in an inlined `if`, `switch`, `catch` or `eval` body, tclvm lost the nested command's value and the arm returned `""`. Example: `if 1 {if 1 {set a 5}}` gives 5 on every C Tcl release; the VM gave `{}`. Under 8.4, `switch` and `eval` are not inlined, so only the nested-`if` forms failed there.
- Root cause is in codegen's value join, `preserve_value_join_result`. The arm's last block is the nested command's continuation (`if_end_N`, `catch_end_N`, inline-block end). It has no statements, so it was treated as an else-less false path, and `""` was pushed after the nested value had already been popped. It now takes back that trailing `pop` instead (`continues_command_value`, `CodegenCtx::take_back_trailing_pop`, which moves labels at the old end back with it). The bytecode now has the shape `tcl::unsupported::disassemble` shows.
- Same class, fixed alongside:
  - A loop ending an arm now hands its `""` to the join. Before, `if 1 {foreach x {1 2} {set y $x}}` returned `2`, and `if {$x} {while 0 {}}; set z 1` left the stack unbalanced.
  - The `remove_trailing_pop` peephole no longer strips the epilogue `pop` of a `catch … var` that ends an arm; it had returned the caught value instead of the code.
- Codegen only: no analyser, ssa or cfg_builder change, and no command-name dispatch. runtime/rust already matched C on every release.

## Validation

Pinned C Tcl from `make ensure-tcl-deps`: 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0.

- [x] Issue probe on fresh `tclvm --tcl-version X`:
  - Before: `{} 5 {} {} {} zero 5 {} {} {}` / `9 10` on 8.4, and `{} {} {} {} {} zero 5 {} {} {}` / `{} {}` on 8.6 and 9.0.
  - After: `5 5 5 pos neg zero 5 6 0 8` / `9 10` on all five releases, matching tclsh.
- [x] New tclsh parity vector `rust/tcl-vm/tests/data/tclsh_parity/nested_arm_value.{tcl,expect}` covers the probe plus the loop and `catch … var` arms, run from both file and stdin. The expectations are each pinned tclsh's output; the harness compares live against any installed tclsh. It fails with the fix stashed (`nested_arm_value on V8_4 from File`) and passes with it.
- [x] Additional probes (catch with and without var/opts, `try`, `try … finally`, loops and `lmap` in arms, `switch` arms holding `if`, triple nesting) match tclsh 8.6 and 9.0.
- [x] `cargo test -p tcl-compiler --no-fail-fast`: 10521 passed, 0 failed, 6 ignored.
- [x] `LANG=C.UTF-8 cargo test -p tcl-vm --no-fail-fast`: 1748 passed, 0 failed.
- [x] `make rust-check`: pass, including `cargo xtask command-backing --check`.
- [x] `make prep-pr`: pass.

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? No. Bytecode emission only; it changes no analysis facts or diagnostics.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3MMf7MtjHZG48h93SS
