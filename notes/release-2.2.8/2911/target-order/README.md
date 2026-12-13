# Array-index substitutions and ordered interpreter deletion

Fresh CLI and settled LSP at `rust` `d3f6e2d34` and PR #2927 `c46b28643` each ran ten fixtures against Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The review binaries came from the PR worktree's passing smoke build. The CLI version stamp still names the base. The archived hashes identify the exact binaries and the two products agree on every diagnostic position. [Tcl outcomes](tcl-results.json) [Rust comparisons](rust.json) [PR comparisons](review-head.json) [Rust binaries](rust-binaries.sha256) [PR binaries](review-binaries.sha256) [Passing CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49179598862)

**C227.** The [array-index report](array-exact.tcl) prints `ok` and `1` on all five Tcl releases. Current `rust` stays clear. The PR adds W140 at CLI 1:79 and LSP 0:78. The [read that stops after creating the child](array-read-stops.tcl) also draws a new W140, while the [explicit index assignment](array-explicit.tcl) stays clear. Both builds miss the W140 in the [array-index deletion](array-delete.tcl). The lexer already recognises the nested command while it consumes the array index. Its span is absent from the positioned word fragments that the interpreter-effect walk receives. Share the existing index capture and preserve the ordering of commands, nested reads and the outer array read. [Inline review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906934642)

**C229.** The [ordered deletion report](delete-exact.tcl) prints `1` on all five Tcl releases. Deletion aborts at the missing first path and never removes the child. Current `rust` stays clear. The PR adds W140 at CLI 1:88 and LSP 0:87. A [duplicate target](delete-duplicate.tcl) and a [target whose creation did not run](delete-false-arm.tcl) expose two more false warnings. Tcl removes the child when it is the [first target](delete-first.tcl), when [both targets exist](delete-both.tcl) and when the earlier target is [created by a taken arm](delete-true-arm.tcl). On those three controls the PR warns where Tcl raises. The shared deletion handler needs proof that each earlier target succeeded before it can remove a later target from the analyser's state. The Tcl 9.0.5 `OPT_DELETE` case returns on the first unresolved path. [Inline review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4906934645)

Across the five profiles the PR adds 25 false warnings and fixes 15 missing warnings in this matrix. The five array-index deletion comparisons remain unchanged. **#2911/C186 is deferred for 2.2.8.** PR #2927 remains open with both findings for the shared interpreter-effect work. The previous [17 compiler regressions and 700 rewrite comparisons](../resolved-protected/namespace-removal/README.md) passed on this PR source. All 250 additional original-versus-rewritten comparisons for these witnesses preserved stdout, stderr, Tcl completion and result, and exit status. [Additional rewrite comparisons](rewrites.json)

```sh
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
