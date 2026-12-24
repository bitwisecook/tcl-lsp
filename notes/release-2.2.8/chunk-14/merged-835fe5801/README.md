# PR #3432 on merged `rust` 835fe5801c

`tcl` built from an empty target directory at `835fe5801c` (`tcl 0.1.0+g835fe580`, Rust 1.101.0). `python3 replay.py` runs the programs of #3369, #3394 and #3478 before and after `tcl opt` in four profiles on tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 (8.6 on for `oo::class`), and prints the optimised iRules of #3393, #3452 and #3457 with their diagnostics.

- #3369: 40 runs, #3394: 60 runs, #3478: 240 runs. Output, first error line and exit status match in all 340.
- #3393, #3452, #3457: read from the optimised text. No store, proc or value the call needs is lost. Nothing was run on a BIG-IP.
