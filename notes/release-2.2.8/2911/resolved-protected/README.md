# W140 after a protected read and inside a renamed `eval`

Fresh gate-built CLI and settled LSP on `f698da880` reproduced both review reports across Tcl 8.4–9.1. The [protected-read witness](protected-exact.tcl) prints `child` and `1` in all five shells while CLI warns at 1:77 and settled LSP at 0:76. The [renamed eval](rename-exact.tcl) prints the same output and warns at CLI 1:70 and LSP 0:69. The [joined form](rename-join.tcl) also succeeds in Tcl and warns at that same path. Both renamed deletion controls and the [single-body shadow](shadow-single.tcl) raise on the missing child in Tcl and lack W140 in both products. [Protected-read review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906491016) [Renamed-eval review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906491023)

The [missing-read control](protected-missing.tcl) still warns at CLI 1:63 and settled LSP 0:62. The [protected deletion after a missing read](protected-delete-missing.tcl) stays clear. The prior [unset](protected-unset.tcl), [global unset](protected-global-unset.tcl), [computed-name unset](protected-computed-unset.tcl) and [in-word unset](protected-ordered-unset.tcl) controls all leave the child missing on the five references. [60 Tcl results](tcl-results.json) [40 fresh comparisons on the reviewed head](review-head.json)

Both new Rust tests failed on the exact review scripts. The other 14 W140 tests passed. With the resolved command name used throughout the nested registry lookups, the rename, joined script, deletion and shadowing cases passed. The protected-read test passes with the existing dominating local value, and the deeper unset control exposed an older constant the analyser still held. The analyser now clears that value using the registry’s variable-removal trait and the ordered argument roles. The known, missing and removed bindings all pass, including the in-word unset. All 16 W140 tests passed. Fresh CLI and settled LSP agree with Tcl on all 60 comparisons. Both exact scripts and the joined rename control stay clear. The renamed deletion warns at CLI 1:91 and LSP 0:90. In the ordered rename control the final eval warns at CLI 4:19 and LSP 3:18. The shadow and removal controls report W140 at the missing child, while the protected deletion after a missing read stays clear. The full compiler suite passed 10,731 tests with six existing ignores. The follow-up also checks equivalent variable names and aliases in the [namespace removal controls](namespace-removal/README.md). [Fresh comparisons](candidate.json) [Candidate patch](candidate.patch) [Binary hashes](candidate-binaries.sha256)

```sh
cargo test --locked -p tcl-compiler --lib 2911
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
