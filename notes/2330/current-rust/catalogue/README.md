# Source encoding catalogue control

The file `cp1252.tcl` has the bytes `70 75 74 73 20 7b 80 7d 0a`. The driver catches the source result and prints the structured error code when present.

```sh
for release in 8.6 9.0; do
  "$TCL_LSP_TCL_BIN_DIR/tclsh$release" check.tcl
  "$TARGET/debug/examples/run_script" --quiet --tcl-version "$release" check.tcl
  "$TARGET/debug/tclvm" --tcl-version "$release" check.tcl
done
```

Pinned Tcl 8.6.18 and 9.0.5 print `€` and `0 {}`. Both candidate Rust runtimes print `1 {unknown encoding "cp1252"}` and `TCL LOOKUP ENCODING cp1252`. Each driver exits successfully because it catches the source error. The test covers the broader encoding name contract of #2330 and the catalogue gap tracked by C28.
