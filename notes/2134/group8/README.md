# #2134 — group 8 evidence

Found while probing #2390 (binary: `claude/adoring-planck-olsw6e-2390` debug `tcl`, base `rust` 79857da2).

`catchcaller.tcl`:

```tcl
proc p {a} {if {$a} {return 1}; return 2}
puts [catch {puts [p maybe]} m]; puts $m
puts [p 0]
```

tclsh 8.4–9.1: `1`, `expected boolean value but got "maybe"`, `2`. `tcl opt --profile full` rewrites `p` to
`proc p {a} {; return 2}` (O112, then O103): O100 seeds `a` = 0 from `[p 0]`, the one caller it sees. The caller
`[p maybe]` is a command substitution inside a `catch` body script, and the call-site set does not include it.
`catchcaller-optdiff.txt` has the per-release table. Controls: `catch {p maybe}` and a top-level `[p maybe]` both
keep the `if` (MATCH on 9.0).
