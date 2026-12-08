# Tcl 9.1 compile-shape differences found under #2542 (C126, C127)

Out of #2542's width scope. Recorded 2026-12-08 by the group 3 agent.

Source: `proc c01 {x} {while {$x} {}};proc c02 {x} {for {} {$x} {} {}};`

tclsh 9.0.5 and 9.1.0 (`tcl::unsupported::disassemble proc`), with tcl dis --dialect tcl9.1 after the width fix:

```text
9.0.5:
MATCH body 0
  tclsh: 0:jump1 2:nop 3:nop 4:nop 5:loadScalar1 7:nop 8:jumpTrue1 10:push1 12:done
  ours:  0:jump1 2:nop 3:nop 4:nop 5:loadScalar1 7:nop 8:jumpTrue1 10:push1 12:done
MATCH body 1
  tclsh: 0:nop 1:nop 2:nop 3:jump1 5:nop 6:nop 7:nop 8:nop 9:nop 10:nop 11:loadScalar1 13:nop 14:jumpTrue1 16:push1 18:done
  ours:  0:nop 1:nop 2:nop 3:jump1 5:nop 6:nop 7:nop 8:nop 9:nop 10:nop 11:loadScalar1 13:nop 14:jumpTrue1 16:push1 18:done

9.1.0 against tcl dis --dialect tcl9.1 (width fix applied):
MATCH body 0
  tclsh: 0:jump 5:nop 6:nop 7:nop 8:nop 9:nop 10:nop 11:loadScalar 16:nop 17:jumpTrue 22:push 27:done
  ours:  0:jump 5:nop 6:nop 7:nop 8:nop 9:nop 10:nop 11:loadScalar 16:nop 17:jumpTrue 22:push 27:done
DIFF  body 1
  tclsh: 0:nop 1:nop 2:nop 3:nop 4:nop 5:nop 6:jump 11:nop 12:nop 13:nop 14:nop 15:nop 16:nop 17:loadScalar 22:nop 23:jumpTrue 28:push 33:done
  ours:  0:nop 1:nop 2:nop 3:nop 4:nop 5:nop 6:jump 11:nop 12:nop 13:nop 14:nop 15:nop 16:nop 17:nop 18:nop 19:nop 20:nop 21:nop 22:nop 23:loadScalar 28:nop 29:jumpTrue 34:push 39:done
```

The skeletons above omit operands. In body 0 on 9.1, tclsh 9.1.0 prints `(17) jumpTrue -6` (to pc 11, the `loadScalar`), and ours prints `(17) jumpTrue -12` (to pc 5, the first blanked nop). In body 1, tclsh 9.1.0 prints `(23) jumpTrue -6` (to pc 17) and has no nops for the empty next clause.

- C126: tclOptimize.c `AdvanceJumps`: the INST_JUMP1/JUMP_TRUE1/JUMP_FALSE1 path inserts `offset` into its hash before adding `delta`, so its second iteration finds the same key and restores the original offset; only the four-byte path follows nops and jumps. 9.1 has only four-byte jumps (its tclOptimize.c handles INST_JUMP/JUMP_TRUE/JUMP_FALSE), so every jump advances.
- C127: tclCompCmds.c `TclCompileForCmd` 9.1.0: `if (!TclIsEmptyToken(nextTokenPtr)) { … BODY(nextTokenPtr, 3); OP(POP); }`; 9.0.5 compiles the next clause unconditionally.
