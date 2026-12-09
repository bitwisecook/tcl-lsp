**Corpus check (2118 files: Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 `tests/` plus tcllib 2.0)**

I compared `tcl diag --json` and `tcl opt --profile full` between `ci`-profile builds of ad097fb36 with and without this change (the same product diff as this head, before it moved onto 14ab98ca7).

- `tcl opt`: 0 files differ.
- `tcl diag`: 27 files differ.
  - 26 lose one diagnostic each, every one a false positive on a store that a one-word `set` reads:
    - W211 on `set r [read $f]` in `proc contents {file} { ...; set r [read $f]; close $f; set r }` (winFCmd.test and winPipe.test on each of the five releases and 8.4's fCmd.test, 11 files).
    - W211 on `set cov` / `set sigma` before a final `set cov` / `set sigma` in tcllib `math/misc.tcl` (two sites, one file).
    - W214 "Parameter 'x' ... is unused" on the K combinator `proc K {x y} {set x}` (14 tcllib files: struct sets/graph/list/stack/tree/queue/prioqueue, clay (two), practcl, uuid, rc4, grammar_me, math/combinatorics.test).
  - 1, `tcl9.0.5/tests/clock.test`, is a harness artefact: the fixed build's `diag` hit the 300 s per-file timeout under load. Re-run alone, both builds give byte-identical JSON.
- No diagnostic was added anywhere.
