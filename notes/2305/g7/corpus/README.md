**Corpus check (2118 files: Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 `tests/` plus tcllib 2.0)**

I compared `tcl diag --json` and `tcl opt --profile full` between `ci`-profile builds of this head (9eaa026a4's product change on b91eb0857) with and without the change.

- `tcl opt`: 0 files differ.
- `tcl diag`: 3 files differ.
  - `tcllib-2.0/modules/nettool/build/build.tcl` loses a false W210 at 92:13 ("Variable 'available_port' is read before it is set; did you mean '::available_port'?"): the top-level `foreach` reads `$available_port($port)`, which the same top level filled through `set ::available_port($x) {}`. In the root namespace these are one array.
  - `tcl8.4.20/tests/basic.test` loses a false W210 for `x` at 679:1. The test body `set ::x global; namespace eval ns { variable x namespace; ... $x }` reads `ns`'s own `x`, which is set.
  - `tcllib-2.0/modules/fumagic/filetypes.tcl` is a harness artefact: the fixed build's `diag` hit the 300 s per-file timeout under load. Run alone, the two builds give byte-identical JSON.
- No diagnostic was added anywhere.
