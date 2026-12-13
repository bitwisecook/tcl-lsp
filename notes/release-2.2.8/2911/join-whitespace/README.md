# W140 around words joined into an `eval` script

All five pinned Tcl releases trim a newline at the end of an argument before joining it with the next argument. The [trailing-newline witness](trailing-newline.tcl) creates `child` and prints `1`. The compound-word candidate before this change warned at CLI 2:22 and settled LSP 1:21. The [comment witness](terminated-comment.tcl) raises `could not find interpreter "child"` because the trimmed newline leaves the creation under the comment. Both products missed W140. The [interior-newline control](interior-newline.tcl) creates `child` after the comment and prints `1`, with both products clear. The [split-word control](split-path.tcl) raises on the distinct path `{   child}`. Tcl joins the two arguments with one space, so extra source padding would give the wrong interpreter name. [Tcl outcomes](tcl-results.json) [Fresh products before trimming](before-trim.json)

The compiler suite before the edge-trim follow-up passed 10,727 tests with six existing ignores. That candidate also preserved every Tcl execution result in 100 original-versus-rewritten compound-word comparisons and 75 switch comparisons. The shared position-preserving join now uses the same edge trim as Tcl's `concat`. The nested walker declines the parsed window if a word crosses an argument boundary, where padding could become word data. With both new tests present and the prior production code restored, the W140 test failed on the first trailing-newline witness and the join test counted three newlines where Tcl kept one. The other 59 tests selected by `concat` passed. The complete suite with the follow-up passed 10,729 tests with six existing ignores. All 14 W140 regressions and all seven positioned-join tests passed. Fresh CLI and settled LSP agree with Tcl on all 20 comparisons. The terminated comment warns at CLI 2:38 and LSP 1:37. The split path warns at CLI 1:54 and LSP 0:53. Both scripts that create the child are clear. [Fresh comparisons](candidate.json) [Candidate patch](candidate.patch) [Binary hashes](candidate-binaries.sha256)

The same binaries reproduce both review fixes and all 55 in-scope compound-word and joined-script comparisons. The five C227 array-index comparisons still reproduce. The older controls add 360 matches and 15 C223 outcomes. The switch controls add 75 matches and five C225 outcomes. All 275 original-versus-rewritten comparisons preserve stdout, stderr, completion, result and exit status. The first `make rust-check` reached the targeted smoke check and found stale Cargo artifacts for the shared registry, lexer and syntax crates. The source still declares all five reported fields and methods. No Cargo command was running when the four affected packages were cleaned. With `CARGO_BUILD_TARGET` set to the explicit host triple, the targeted smoke ownership check and all of `make rust-check` passed. The pinned Tcl source encoding check passed. `make prep-pr` is compiling its targeted smoke tests. [Replay counts](replay-summary.json) [Compound-word and joined-script results](compound-concat.tsv)

```sh
cargo test --locked -p tcl-compiler --lib concat
cargo test --locked -p tcl-compiler --lib 2911
cargo test --locked -p tcl-compiler --lib concat_script_window_tests
"$reference_tclsh" "$fixture"
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
