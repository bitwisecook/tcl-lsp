# wnest

W210 on `$a` after one or two scripts that run in another frame. 6,162 programs on Tcl 8.6.

- Wrappers: `uplevel #0` (literal and as a list), `namespace eval` (new, global and in a called procedure), `apply`,
  `catch`, `if`, `foreach`, `eval` and `namespace inscope` around them.
- Inner scripts: set, link, unset or only maybe set `a`, call a helper, or do nothing.
- Readers: `puts $a`, `expr`, and a read behind an unrelated `info exists`.
- Places: top level, procedure, `namespace eval` and a `tcltest` body.

Run it from this folder, with the builds as `../../bin/tcl-NAME` and `tclsh8.6` on `PATH`:

```bash
python3 p.py 8.6 NEW OLD
```

`SHARE=1/8` runs a part. The whole set takes about 7 minutes with two builds on four busy cores.

`vs OLD raises LOST` must be 0: those programs stop with `can't read "a": no such variable`, and only OLD warns.
`vs OLD runs NEW` must be 0: those are new false warnings. `runs LOST` are false warnings that are gone.

| Build | false | silent | true lost against 14b35aa9d0 |
| --- | --- | --- | --- |
| 14b35aa9d0 | 863 | 1336 | |
| 5a72e7c3d3 | 394 | 1651 | 315 |
| 2ac24a855f | 394 | 1644 | 308 |

Smallest fault on the last two: `uplevel #0 {foreach a {} {}}`, then `puts $a`.
