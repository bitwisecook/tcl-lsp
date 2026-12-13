# W140 after a variable fragment and a concatenated script

Two review findings on `b77823663` reproduce across Tcl 8.4–9.1. The [variable-headed word](variable-exact.tcl) prints `child` and `1`. Fresh CLI reports W140 at 1:69 and settled LSP at 0:68. The [nested `eval` concatenation](concat-exact.tcl) prints `1`. CLI warns at 1:47 and settled LSP at 0:46. The exact product regression failed on all ten comparisons. [Variable-word review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4905967774) [Concatenation review](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4905967776)

Both corresponding deletion controls raise in Tcl and lack W140 on the reviewed head. The quoted and standalone controls stay clear. A missing variable in a protected word stops that word before the following substitution. A shadowed `eval` leaves the child missing. The [array-index control](variable-index.tcl) also succeeds on all five Tcl releases while both products warn. C227 records that remaining case. [All 60 Tcl outcomes](tcl-results.json) [All 60 product comparisons](review-head.tsv)

The initial draft visits positioned command fragments after the leading variable. It retains the existing protected-read control. It uses the registry's concatenation trait and the same positioned join as standalone `eval`, with one cached parse of the joined script for both walks. An unproved frame retains possible execution. The Rust tests cover both exact cases, direct deletion, protected deletion and a shadowed `eval`. On the reviewed production source, both new tests failed on their exact witnesses and all 11 earlier tests passed. The draft now copies the invocation results out of the shared walk before mutating the analyser. All 13 regressions pass with the follow-up. Fresh CLI and settled LSP match Tcl in 55 comparisons, including the ten exact report comparisons. Definite deletion warns at CLI 1:90 and LSP 0:89 in the variable word, and at CLI 2:47 and LSP 1:46 in the joined script. Both protected-deletion controls stay clear and the missing-variable and shadowed-command controls still warn. The five C227 comparisons reproduce the separately tracked array-index warning. The full compiler suite, earlier comparisons and local gates are running. [Candidate patch](candidate.patch) [Fresh candidate comparisons](candidate.tsv) [Binary hashes](candidate-binaries.sha256)

```sh
cargo test --locked -p tcl-compiler --lib w140_visits_substitutions_after_a_variable_fragment_2911
cargo test --locked -p tcl-compiler --lib w140_follows_concatenated_scripts_in_substitutions_2911
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$fixture" --tcl-bin "$products/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$fixture" --server-bin "$products/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```
