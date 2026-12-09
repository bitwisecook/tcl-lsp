| witness | tclsh 8.4.20 / 8.5.19 / 8.6.18 / 9.0.5 / 9.1.0 | W140 before (79857da256) | W140 after |
| --- | --- | --- | --- |
| `w1-uncalled.tcl` | raises (line 5) | — | 5 |
| `w2-called-before.tcl` | runs | — | — |
| `w3-proc-user.tcl` | runs | 2 | — |
| `w4-transitive.tcl` | runs | — | — |
| `w5-callback.tcl` | runs | — | — |
| `w6-uncalled-chain.tcl` | raises (line 5) | — | 5 |
| `w7-test-body.tcl` | runs | — | — |
| `w8-eval-before-call.tcl` | raises, caught | — | 4 |
| `w9-proc-eval-first.tcl` | runs | 2 | — |
| `w10-no-create.tcl` | raises (line 4) | 2,4 | 2,4 |
| `w11-proc-eval-lib.tcl` | runs | — | — |
| `w12-called-after.tcl` | raises (line 4) | — | 4 |
| `w13-loadtime-then-body.tcl` | runs | — | — |
| `w14-set-create-before-use.tcl` | runs | 2 | — |
| `w15-set-create-called.tcl` | runs | — | — |
| `w16-set-create-uncalled.tcl` | raises (line 4) | — | 4 |
| `w19-transitive-then-direct.tcl` | runs | — | — |
| `w20-dynamic-body.tcl` | runs | — | — |
| `w21-method-calls-creator.tcl` | no TclOO / no TclOO / runs / runs / runs | — | — |
| `w22-dynamic-caller.tcl` | runs | — | — |
| `w23-dynamic-grandcaller.tcl` | runs | — | — |
