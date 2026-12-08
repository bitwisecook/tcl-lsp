# Pinned cp1252 profiles

Use `tclsh8.5`, `tclsh8.6`, `tclsh9.0` or `tclsh9.1` on `profiles.tcl` and `source-undefined.tcl`. The second script sources `undefined-c1.tcl`, which has a literal `0x81` in braced text. The checked receipt paths preserve the temporary directory used in the replay.

- Tcl 8.5.19 and 8.6.18 decode `0x81` as U+0081 (hex `c281`) and encode unrepresentable U+4E2D as `?` (hex `3f`).
- Tcl 9.0.5 and 9.1.0 report `TCL ENCODING ILLEGALSEQUENCE 0` for both default and strict conversion. `replace` returns U+FFFD on decode and `?` on encode. `tcl8` retains the Tcl 8 values.
- Tcl 9 `source -encoding cp1252` on the undefined byte reports `POSIX EILSEQ`. Tcl 8 returns U+0081. The upstream table change is in `versioned-tables.diff`.
