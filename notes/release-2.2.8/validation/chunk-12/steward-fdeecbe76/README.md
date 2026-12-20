# Independent C54 and C206 replay on `fdeecbe76`

On 20 December 2026, independent validation used a clean isolated checkout of merged `rust` `fdeecbe762a4981629f829de5ce46744e757602c`, with a fresh Cargo target and pinned references Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Both TclVM and the standalone runtime were built locally. The final standalone build uses libtommath from the pinned Tcl 9.0.5 source. [Commands](commands.txt) [Binary hashes](binaries.sha256)

- C54 passed 30/30 comparisons across the three archived caught-substitution and loop-completion witnesses. Both engines match native stdout, stderr and exit status.
- C206 passed 10/10 comparisons. Both engines match native stdout, stderr, exit status and all four physical channel-output byte sequences (cp1252, EBCDIC, ASCII and ISO-8859-1).

The standalone build without libtommath lacked the required `if` and `for` paths. The final receipt uses the rebuilt binary. The earlier Tcl 9.0.4 and 9.1b0 rows remain pending because those reference executables were unavailable. The legacy Tcl-side file readback and the other open encoding findings retain their recorded dispositions. [Raw paired results](results.jsonl)
