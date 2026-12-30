# woren: random TclOO programs, every name renamed through the server, each result run in Tcl
`SEED=1 N=250 J=3 python3 gen.py SERVER 8.6` or, with the 9.x forms (`classmethod`, `private`, properties, `link`, `callback`), `NINE=1 … 9.0,9.1`. About half of the programs have two files.
- BREAK (another result without a refusal) and EXC must be 0. BASE: the program itself fails, not counted.
- REFUSED lists the refusals of a rename to a free name by reason. True: replacing the word everywhere as text keeps the output, so a safe rename exists; read those to find needless refusals.
- `one.py NAME VERSION` (same SEED, N, NINE) prints a program; `small/` holds reduced ones: `s.py`, `s2.py`, `s3.py`.
