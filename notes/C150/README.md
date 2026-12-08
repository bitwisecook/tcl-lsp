# C150 — TclVM lacks the Tcl 8.x global alternate path for relative qualified variable names

Found by group 11 while fixing #2311 (2026-12-08).

C 8.4–8.6 (`ObjFindNamespaceVar` with `TclGetNamespaceForQualName`'s alternate path) look up a relative
qualified variable name such as `rel::q` from the context namespace first. When that path has no such
variable, they try the same spelling from `::`. Creation still targets the context path, and gives
"parent namespace doesn't exist" when that path is missing. Tcl 9.0 dropped the alternate path (TIP 278).

Script: `C150/relative-qualified.tcl` (the rows of `runtime/rust/tests/qualified_var_release.rs`).

```
H=notes/2311/group11/harness
$H/oracle.sh C150/out C150/relative-qualified.tcl
$H/standalone.sh C150/out C150/relative-qualified.tcl sa-base <run_script at rust 79857da2>
$H/standalone.sh C150/out C150/relative-qualified.tcl sa-fix2311 <run_script with the #2311 fix>
target/debug/tclvm --tcl-version R C150/relative-qualified.tcl   # tclvm at rust 79857da2
```

| engine | 8.4 / 8.5 / 8.6 | 9.0 / 9.1 |
|---|---|---|
| C 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 | alternate path: `rootrel`, `W 0`, `ak`, `subq`, … | no alternate path |
| standalone base 79857da2 | wrong in 8 rows (9.x rules), plus the #2311 upvar rows wrong under 9.x | wrong in the 2 upvar rows |
| standalone with the #2311 fix | matches C in all 12 rows | matches C |
| tclvm 79857da2 | **wrong in 10 of 12 rows** (gives the 9.x answers) | matches C |

The standalone runtime is fixed together with #2311: the shared `vars::qualified_home` owner adds the
alternate candidate. The TclVM's own resolver still lacks it, and that belongs to groups 2/12. When the VM
learns it, the rows can move into the shared `rust/tcl-vm/tests/data/tclsh_parity` vectors. Outputs are in
`C150/out/`.
