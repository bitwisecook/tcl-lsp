# W140 after a protected read and inside a renamed `eval`

Fresh gate-built CLI and settled LSP on `f698da880` reproduced both review reports across Tcl 8.4–9.1. The [protected-read witness](protected-exact.tcl) prints `child` and `1` in all five shells while CLI warns at 1:77 and settled LSP at 0:76. The [renamed eval](rename-exact.tcl) prints the same output and warns at CLI 1:70 and LSP 0:69. The [joined form](rename-join.tcl) also succeeds in Tcl and warns at that same path. Both renamed deletion controls and the [single-body shadow](shadow-single.tcl) raise on the missing child in Tcl and lack W140 in both products. [Protected-read review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906491016) [Renamed-eval review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906491023)

The [missing-read control](protected-missing.tcl) still warns at CLI 1:63 and settled LSP 0:62. The [protected deletion after a missing read](protected-delete-missing.tcl) stays clear. The [unset control](protected-unset.tcl) also leaves the child missing in all five pinned Tcl versions. Both new Rust regressions and their controls are written. The first default Cargo run picked up older crate artifacts, and the test is repeating with an explicit host target. [45 Tcl results](tcl-results.json) [40 fresh comparisons on the reviewed head](review-head.json)

```sh
cargo test --locked -p tcl-compiler --lib 2911
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
