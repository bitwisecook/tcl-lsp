# W140 inside command substitutions

The [exact report](repros/exact.tcl) contains one statement-level evaluation and two command substitutions. Run each line separately to observe the three missing-child errors, since the first error would stop the complete script. The [procedure form](repros/proc.tcl) also raises `could not find interpreter`. The [uncalled creator](repros/uncalled-creator.tcl) and [no creator](repros/no-creator.tcl) come from the earlier #2289 investigation. [#2911](https://github.com/bitwisecook/tcl-lsp/issues/2911)

Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 agree on all cases. Creating the child before evaluation works, including when creation supplies the path argument. Creating it after the evaluation or deleting it beforehand raises the missing-child error. A skipped deletion leaves the child available. Child paths are relative to the enclosing interpreter, and the empty and whitespace-only paths select the current interpreter. Tcl also executes the replacement `interp` procedure without an interpreter lookup. [110 Tcl results](tcl-reference.json)

Run the cases from the ordinary issue worktree. Set `repro` to a fixture in [repros](repros) and repeat with `release` set to `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

```sh
export CARGO_PROFILE_DEV_OPT_LEVEL=1 CARGO_PROFILE_TEST_OPT_LEVEL=1
cargo clean
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
"tclsh$release" "$repro"
```
