# #2542 runtime parity (2026-12-08)

`runcmp.py -q TCLVM FILE...` runs each file under `tclsh<v>` and
`tclvm --tcl-version <v>` for v in 8.4 8.5 8.6 9.0 9.1 and compares stdout,
stderr and exit status. Files: `repro/run2542.tcl` (every operand-width
body plus `-errorstack`/`info frame` probes), `repro/p2542.tcl` and the 72
corpus snippets (74 files).

```
python3 bin/runcmp.py -q bin/tclvm-new  $F > 2542-run-new.txt
python3 bin/runcmp.py -q base/tclvm     $F > 2542-run-base.txt
2542-run-base.txt:TOTAL 8.4:68/74 8.5:72/74 8.6:71/74 9.0:72/74 9.1:72/74
2542-run-new.txt:TOTAL 8.4:68/74 8.5:72/74 8.6:71/74 9.0:72/74 9.1:72/74
diff 2542-run-base.txt 2542-run-new.txt  -> identical
```

The change alters no executed result on any release. The remaining
mismatches are the same before and after and belong elsewhere:
- 8.4 `array for` / `lmap` etc. corpus snippets that 8.4 lacks (error text
  differences);
- `run2542.tcl` on 8.6-9.1: `-errorstack` shows
  `INNER {invokeStk1 expr {$x + 1}}` where tclsh shows `INNER {add q 1}`:
  that is the generic `[expr]` invoke of #2490, not a width.
