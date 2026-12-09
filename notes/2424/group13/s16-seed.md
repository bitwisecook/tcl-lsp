# S16 shared seed (#2867 interpreter_namespaces + #2870 ensembles_by_implementation)

Probe (`children.tcl`, pinned tclsh): which `::tcl::<ensemble>` namespaces a fresh interpreter holds.

| release | `namespace children ::tcl` |
|---|---|
| 8.4.20 | (none) |
| 8.5.19 | chan clock dict info mathfunc mathop string unsupported |
| 8.6.18 | array binary chan clock dict encoding file info mathfunc mathop namespace prefix string unsupported zlib |
| 9.0.5 | 8.6 set + Pkg process zipfs |
| 9.1.0 | 9.0 set + timer unicode |

`PRIVATE_TCL_NAMESPACES` carries no per-release availability, and #2870's seed loop keys only on
`commands.contains_key(<ensemble>)`, which is true for `string`, `array`, `info`, `file`, ... on 8.4.
For `ensembles_by_implementation` that over-approximation only distrusts more (safe). Seeding
`interpreter_namespaces` from the same loop would claim `::tcl::string` exists on 8.4 and `::tcl::array`
on 8.5, making `proc ::tcl::array::f` an exact binding where tclsh raises `unknown namespace`.
The seed has to be gated by release (8.5: chan clock dict info string; 8.6+: also array binary encoding
file namespace; zlib depends on the build, so leave it out).
