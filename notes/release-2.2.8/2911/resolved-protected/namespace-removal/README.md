# Variable removal through qualified names

The same fresh candidate that matched the initial 60 comparisons missed W140 on four more removal controls in all five Tcl profiles. In the [leading colon run](root-colon-run.tcl), [current namespace](namespace-absolute.tcl), [relative spelling](root-relative.tcl) and [global alias](alias-unset.tcl) scripts, all five Tcl interpreters raise because the read stopped the child creation. Fresh CLI and settled LSP were quiet on those 20 comparisons. The [namespace value that remains bound](namespace-present.tcl) still creates the child and is quiet on all five profiles. [Tcl outcomes](tcl-results.json) [Fresh product comparison](before.json)

The first draft invalidated the variable value by its written spelling. The follow-up uses the shared canonical namespace name for a removal in the current namespace and uses local scalar facts for the protected read. The tracked variable definition must identify a local cell, so an alias does not supply that proof. The Rust controls cover the four errors and the successful namespace case.

The earlier candidate passed 10,731 compiler tests. It also matched 570 of 595 earlier diagnostic comparisons, reproduced the 25 C223, C225 and C227 cases, and preserved all 575 prior rewrite outcomes. The earlier wrapper stopped after `make rust-check`. The fresh follow-up CLI and settled LSP now match Tcl on all 85 protected-read and renamed-command comparisons across the five pinned releases. W140 returns at the child path for all 20 removed-value cases, and the five bound namespace controls stay clear. [Fresh comparisons](candidate.json) [Candidate patch](candidate.patch) [Binary hashes](candidate-binaries.sha256)

The full replay matched 595 diagnostic comparisons and reproduced the 25 C223, C225 and C227 outcomes. All 700 original-versus-rewritten comparisons preserved stdout, stderr, Tcl completion and result, and exit status. The complete compiler suite passed 10,732 tests, including all 17 focused W140 regressions, with six existing ignores. [Replay totals](candidate-summary.json) [425 protected-read and rename rewrite comparisons](candidate-rewrites.json)

The tested source is pushed at `c46b28643`. Both `make rust-check` and `make prep-pr` passed, including all 30 smoke tests. The two review threads have replies and a fresh review was requested. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49179598862) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49179598865) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7682703138)

```sh
cargo test --locked -p tcl-compiler --lib 2911
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
