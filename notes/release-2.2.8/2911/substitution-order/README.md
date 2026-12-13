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
