# #3162, #3132, #3159, #3131, #3161, #3163: stores a script reads

PR #3299 merged at `rust` `733e64dd4`.

Replay from a from-scratch build of the merge (`rm -rf target`, `cargo build --locked -p tcl-cli`), Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0:

- `programs/`: the ten filed programs. 49 of 49 runs print what the original prints (`rust` `c70ddb11b`: 0 of 49). #3131 needs `apply`, so it is not run on 8.4.
- `matrix.py`: 804 programs on each release, 0 changed. `rust` `c70ddb11b` changed 434 on 8.6.

Raw output: `raw/merged-733e64dd4.txt`. `matrix.py` has scratch paths at its top; set `TCL` and edit `PIN` to run it elsewhere.

Cost: tcllib 2.0, 1,913 rewrites to 1,912 (one correct O126 in `dns/ipMore.tcl` is lost).
