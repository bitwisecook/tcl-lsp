# W140 around words joined into an `eval` script

All five pinned Tcl releases trim a newline at the end of an argument before joining it with the next argument. The [trailing-newline witness](trailing-newline.tcl) creates `child` and prints `1`. The compound-word candidate before this change warned at CLI 2:22 and settled LSP 1:21. The [comment witness](terminated-comment.tcl) raises `could not find interpreter "child"` because the trimmed newline leaves the creation under the comment. Both products missed W140. The [interior-newline control](interior-newline.tcl) creates `child` after the comment and prints `1`, with both products clear. The [split-word control](split-path.tcl) raises on the distinct path `{   child}`. Tcl joins the two arguments with one space, so extra source padding would give the wrong interpreter name. [Tcl outcomes](tcl-results.json) [Fresh products before trimming](before-trim.json)

The compiler suite before the edge-trim follow-up passed 10,727 tests with six existing ignores. That candidate also preserved every Tcl execution result in 100 original-versus-rewritten compound-word comparisons and 75 switch comparisons. The shared position-preserving join now uses the same edge trim as Tcl's `concat`. The nested walker declines the parsed window if a word crosses an argument boundary, where padding could become word data. With both new tests present and the prior production code restored, the W140 test failed on the first trailing-newline witness and the join test counted three newlines where Tcl kept one. The other 59 tests selected by `concat` passed. The complete suite with the follow-up passed 10,729 tests with six existing ignores. All 14 W140 regressions and all seven positioned-join tests passed. The fresh product comparisons are running.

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
