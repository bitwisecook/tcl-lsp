# wfold

Random constants in many spellings (octal, hexadecimal, digit groups, quoted, braced, not numeric, too large) through `expr`, `if`,
`switch`, `for`, `while`, `incr`, string, list, `format` and `subst` commands. The output of `tcl opt` and `tcl opt --profile full`
must print what the original prints.

Run it from this folder, with the builds as `../../bin/tcl-NAME` and `tclsh8.4` to `tclsh9.1` on `PATH`:

```bash
SEED=1 N=600 python3 p.py 8.6 NEW OLD
```

600 programs with two builds take about 30 seconds. `WORSE` must be 0. `SHARE=i/n` runs a part.

Seeds 2 to 5 with 600 programs on all five releases: bb18f36ac and 14b35aa9d0 are wrong on the same programs, 100 results each
(both profiles counted). Causes seen: `in` and `ni` bracketed as if they bound tighter than comparisons, `~~` removed from a
floating-point number, and a different first error.
