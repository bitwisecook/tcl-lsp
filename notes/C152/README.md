# C152 — `incr` of a name in a missing namespace reports the wrong operation and error code

Found by group 11 while fixing #2311 (2026-12-08). Script: `C152/incr-missing-namespace.tcl`.

| release | C message for `incr nosuchns::cnt` | C `-errorcode` | standalone and tclvm (79857da2) |
|---|---|---|---|
| 8.4.20 | `can't read "nosuchns::cnt": no such variable` | NONE | match |
| 8.5.19 | `can't read "nosuchns::cnt": parent namespace doesn't exist` | NONE | `can't set …` |
| 8.6.18, 9.0.5, 9.1.0 | `can't read "nosuchns::cnt": parent namespace doesn't exist` | `TCL LOOKUP VARNAME nosuchns::cnt` | `can't set …`, `NONE` |

The `set nosuchns::cnt 1` control (row L) also carries `TCL LOOKUP VARNAME nosuchns::cnt` from 8.6 on,
where both engines give NONE. The standalone results are the same with and without the #2311 fix. Outputs
are in `C152/out/`.
