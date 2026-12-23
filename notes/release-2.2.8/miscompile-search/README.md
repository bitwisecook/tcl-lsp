# Miscompile search, 23 December

Programs from a differential search of `tcl opt`, `tcl minify` and TclVM against tclsh, rerun by the steward on `rust` `569b1f540` and shipped v2.2.7. `results-*` has one line per program: key, index, kind, release, current `rust`, v2.2.7, then wanted and actual output. Lines marked `BAD` are open defects unless a fix on a branch covers them.

```bash
NEW=path/to/tcl OLD=path/to/v2.2.7/tcl VM=path/to/tclvm python3 run.py 8.6
```

| Chunk | Keys |
|---|---|
| 04 | `paren` `o115` `strexpr` `foreachq` `brace` `result` `o104` `o122` |
| 11 | `foreach1` `for` `catch` `foreache` `subst` (#3299 may cover `subst`) |
| 13 | `vappend` `vcatch` `vcatchret` `verrinfo` `vquote` `rpow` |
| 14 | `mabbr` `mbody` `mname` `minvalid` |
| 03 | `foreach3281` is #3281 |

`paren` 2 and 3 fail in `minify` through the expression renderer, which 04 owns. The search session files one issue per cause.
