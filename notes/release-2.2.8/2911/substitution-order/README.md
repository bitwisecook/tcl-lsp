# W140 after a substitution aborts the first protected command

The [exact script](first-command-substitutions.tcl) places `[error early]` before `[interp delete child]` in the same command of a `catch` body. Tcl completes the catch, keeps the child and prints `1` on all five pinned releases. Reversing the substitutions raises the missing-interpreter error. The initial protected-statement candidate reports W140 at CLI 3:19 and settled LSP 2:18 for both orders. [Initial product results](first-candidate.tsv)

The [35 Tcl executions](tcl-results.json) also cover two commands in one substitution, both substitutions in a quoted word, a nested catch, an error while constructing the delete command's arguments and an actual deletion after the catch resumes.

Run each fixture from this directory with `tclsh8.4`, `tclsh8.5`, `tclsh8.6`, `tclsh9.0` and `tclsh9.1`. Use a fresh issue-worktree build for both diagnostics surfaces.

```sh
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$path" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "tcl$release" --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$path" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
```

The added compiler regression failed on the first-substitution script with W140 on the final eval. It expects an empty diagnostic list.

```sh
cargo test --locked -p tcl-compiler --lib w140_standalone_protected_body_can_stop_before_deletion_2911
```

The candidate carries protection into the existing word and script walks. A later command or substitution can leave the interpreter unchanged when an earlier step stops evaluation. No additional parse is needed.

All seven compiler regressions and the [35 new fresh product comparisons](candidate.tsv) passed. The exact error-first case is quiet on both surfaces. The reversed case retains W140 at CLI 3:19 and settled LSP 2:18. A deletion after the catch also warns, at CLI 4:19 and settled LSP 3:18.

The same build repeated all 250 earlier case and profile comparisons with unchanged observed results, including all 15 earlier #2289 checks. All 285 comparisons pass.

The compiler, registry and language-server suites passed 10,721, 1,487 and 2,547 tests. `make rust-check` passed. `make prep-pr` is running on the same candidate.

The local candidate `fc6bc1cb7` passed both pre-PR gates and all 30 smoke tests. The smoke-built CLI and server repeated all 35 substitution-order comparisons. The merge from `rust` `d3f6e2d34` moved one source reference in the generated registry ledger. The ledger was regenerated on the combined tree at `07e29ffe5`. The combined tree passed all 285 fresh comparisons, all seven focused regressions and the compiler, registry and language-server suites with 10,721, 1,487 and 2,553 passing tests. Both pre-PR gates and all 30 smoke tests passed. The gate-built binaries repeated the 35 substitution-order comparisons. PR #2927 is at `07e29ffe5`. The review finding has a verified reply and the follow-up review is requested. Performance passed and CI is running. [Review reply](https://github.com/bitwisecook/tcl-lsp/pull/2927#discussion_r4903338866) [Review request](https://github.com/bitwisecook/tcl-lsp/pull/2927#issuecomment-7669736321) [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49092597173) [Performance](https://github.com/bitwisecook/tcl-lsp/actions/runs/49092597138)
