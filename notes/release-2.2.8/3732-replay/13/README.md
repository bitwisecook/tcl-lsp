# Chunk 13's issues of #3732 on merged `rust`

Build of `rust` a059a8b845 (Rust 1.101.0), 2026-12-30. tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each program runs as written, after `tcl opt` (standard and full), after `tcl minify --aggressive`, and in `tclvm`; exit code, output and the first line of an error must be those of tclsh. The program is `replay.py`, its output `output.txt`.

| Issue | Programs | Runs | Differ | Result | Left |
|---|---|---|---|---|---|
| #3639 | 180, on 8.4 to 9.1: the issue's line, six ways to unwrap a body, five uses of the value, six spellings of a number | 3,600 | 0 | repaired | nothing |
| #3684 | 48, on 8.5 to 9.1 (`apply` starts in 8.5): the issue's program, its other five forms, `eval [list expr $c]` and `catch {expr $c}`, with the lambda in a variable, in a substitution and in an `if`, a procedure in its place, and a write in the text | 768 | 0 | repaired | nothing |

The same programs with v2.2.7 on tclsh 8.6 (`output-v2.2.7.txt`) show that they find the faults. That run leaves out `tclvm`.

Both issues can be closed. #3732 repairs no other issue of chunk 13. Not replayed here: #3702 to #3715 and #3735, which wait for pull request 10.
