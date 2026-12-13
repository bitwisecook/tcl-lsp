# W140 inside a list-form switch arm

The [reported script](exact.tcl) prints `1` on every pinned Tcl release. Fresh PR binaries at `326cef19d` report W140 at CLI 1:58 and settled LSP 0:57 on all five profiles. The list-form default and fall-through arms produce the same false warning. The inline arms stay quiet. [Review finding](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4905307238) [Fresh comparisons](pr-head.tsv) [45 native Tcl runs](tcl-results.json)

No match, an unselected creation and a literal pattern that spells an interpreter command all raise a missing-child error and retain W140. A selected deletion still lacks W140. A clause list read from a variable supplies a separate value-dependent control. It prints `1` in Tcl and draws W140 in both products.

The nested diagnostic walk currently treats the whole written case list as one script. The invocation walk already decodes the list through the registry case descriptor. Both walks share positioned child syntax. The regression exercises the selected creation in the review, the related list shapes and the existing missing-child controls. Before the fix, the exact witness failed with `left: [1]` and `right: []`. The [draft patch](candidate.patch) shares the positioned list and arm parses between the two walks and passes the already-decoded list values to the registry selection transfer. All ten focused W140 tests passed, including the review regression and the prior interpreter controls. The first candidate build matches 65 of the 70 fresh CLI and settled LSP comparisons across the literal and additional controls. The remaining five are the computed-list control, recorded as C225. [Original comparisons](first-candidate.tsv) [Additional comparisons](additional-controls/first-candidate.tsv)

The glob, regexp and unselected-delete controls succeed on all five Tcl releases. A user-defined `switch` and a `default` pattern before the final arm retain the missing-child error. [Additional Tcl results](additional-controls/tcl-results.json)

The escaped-pattern controls exposed a second W140 gap in that candidate. An unselected creation and a selected deletion both make Tcl raise on every pinned release. Both products omitted W140 in all ten fresh comparisons. The new regression failed on those outcomes before the draft began sharing the lexer's decoded list values and its release agreement. All 11 focused W140 tests passed with the lexer change. The rebuilt CLI and settled LSP also match Tcl in every escaped-pattern comparison. W140 points to CLI 1:60 and LSP 0:59 for the unselected creation, and CLI 2:61 and LSP 1:60 for the selected deletion, across all five Tcl profiles. [Fresh comparison table](escaped-patterns/candidate.tsv) [Binary hashes](candidate-binaries.sha256) [Escaped-pattern witnesses and results](escaped-patterns)

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
cargo test --locked -p tcl-compiler --lib w140_follows_selected_case_list_bodies_in_substitutions_2911
```

The rebuilt products match Tcl on all 75 written and inline controls. The five computed-list comparisons still reproduce C225. The previous W140 suite also replayed 385 native Tcl executions and all 375 fresh CLI and settled LSP pairs. Its 360 matching pairs and 15 C223 outcomes reproduced. The lexer, syntax, registry and full compiler suites passed, including 10,725 compiler tests and all 16 real WASM link tests. The LSP suite passed all 2,553 tests. `make rust-check` passed. The encoding table check also passed with the pinned Tcl source directory supplied explicitly. `make prep-pr` is building its smoke suite. [Complete candidate switch-arm results](candidate.tsv)
