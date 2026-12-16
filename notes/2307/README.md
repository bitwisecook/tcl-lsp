# #2307 — O107 + O101 on a `for` whose test folds false

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Re-check on rust 79857da2 (+ #2382 branch; that change does not touch this path)

`target/debug/tcl opt --profile full exact.tcl` (issue program plus `puts [p]`):

```
proc p {} {
    set go 0
    for {} {0} {} {  }
    
}
puts [p]
# O101  Fold constant expression
# O107  Eliminate unreachable dead code
# O109  Eliminate dead store
```

The reported arity defect is gone: all four `for` words survive and every pinned tclsh accepts the loop.
The program still changes: O109 deletes the final `incr go`, which is the procedure's implicit result.

```
8.4 orig=[1] opt=[]   8.5 orig=[1] opt=[]   8.6 orig=[1] opt=[]   9.0 orig=[1] opt=[]   9.1 orig=[1] opt=[]
```

(tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0; stdout shown, exit 0 on both sides.)

## Ownership

This remainder is C49 (script-result observation). The deletion is made by the shared dead-store emitter in
`optimiser/elimination.rs`, which group 7 is changing for #2216 and #2264 (final named read's store).
The fact it lacks, which command's result is the body's result, is a CFG fact (group 10), but the consumer
is group 7's. Held until group 7 says whether their #2264 routing covers the implicit result, to avoid two
edits to the same emitter. Group 10 continues with its other issues meanwhile.

## Fixed by PR #3072, merged at `rust` `13bd4b78` (chunk 03)

A store in a body's final command makes the procedure's result, so O109, O126 and O108 now skip it (`optimiser::elimination::final_command_span`). An iRule event handler (`::when::*`) has no result.

Replay: clean checkout of `rust` `13bd4b78`, debug `tcl`. `replay.sh` runs 7 fixtures (`fixtures/`: the issue program, a call through `$c`, a final `if`, a folded `append`, an overwritten result, and the unused-store control) on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 under the readability, standard, full, aggressive and default profiles. It compares stdout, stderr, the exit status and the result through `source` (the script name in error traces is normalised).

Result: 175/175 match (`replay-13bd4b78.txt`). `incr go` and `set x 2` survive, while O109 still deletes `set u 1` in the control and `set c 1` in the overwritten-result fixture.
