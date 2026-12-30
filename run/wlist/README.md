# wlist: W210 after a script built by `list`, `concat`, `linsert` or `format`
`KNOWN=1 python3 p.py 8.6 NEW OLD...` with builds as `../../bin/tcl-NEW` (or `BIN=folder`). About 1 minute for two builds.
Each program runs a script that can't set `b`, then reads `b`. Truth comes from tclsh, for both values of `$c`: `true` fails always, `some` for one value, `never` not at all. `truth-8.6.tsv` holds it for the 564 programs of `KNOWN=1`; `TRUTH=1` writes it again.
- `KNOWN=1`: the script's command word is written out (`[list puts $c]`). `true LOST` and `never FALSE NEW` must be 0 against v2.2.7 and against 7, and `true NEW` of 9 must stay.
- Without it: also scripts known only at run time (`$s`, `[list $n 1]`); those are the accepted limit.
On 30 Dec, of 520 true ones: v2.2.7 422, pull request 7 (4897fe229e) 355, 9 (b76e5cb981) 205.
