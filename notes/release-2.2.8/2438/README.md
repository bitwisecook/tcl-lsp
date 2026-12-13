# #2438 and C215 string repeat containers

The [exact issue](report.tcl) prints one empty line on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The [index range control](repeat-range.tcl) prints `{} a`. Its first index is outside the returned string and its second index selects the last character. The earlier literal, assigned, nested and shadowed cases preserve the controls for W230 and W232. [55 Tcl reference runs](tcl-results.json)

- The [leading-zero count](radix-control.tcl) gives eight copies on Tcl 8.4–8.6 and ten on Tcl 9.0–9.1. The index at eight returns the empty string on the former releases and `a` on the latter.
- The [invalid octal count](invalid-count-control.tcl) raises on Tcl 8.4–8.6. Tcl 9.0–9.1 reads it as a decimal count of nine and returns the empty string at index nine.
- The [hexadecimal count](repeat-prefix.tcl) gives three copies on all five releases. The [zero and negative counts](repeat-zero.tcl) give empty strings.
- The [shadowed repeat](repeat-shadow.tcl) selects `a` at index nine. Its `string` command resolves to a local procedure that returns ten copies.

Run each fixture by file name from this directory to preserve the trace shown on Tcl errors. From the issue worktree, compare the fresh diagnostics and the optimiser output using the exact pinned interpreters.

```sh
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"$CARGO_TARGET_DIR/debug/tcl" opt --profile full --dialect "tcl$release" "$path"
```
