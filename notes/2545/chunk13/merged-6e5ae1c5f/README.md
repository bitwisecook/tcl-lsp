# #2545 C24 and C25 clean merged replay

[PR #3065](https://github.com/bitwisecook/tcl-lsp/pull/3065) merged at
`6e5ae1c5f7a00fb54a97c923b267d56e8ca83720`. The first parent is
`00af07f43983b3ff9b339ca98d23cbb5cccb86af` and the second parent is
reviewed `6e04143c91b100710614fb21e141fb4bd59e7bce`. The merge
and reviewed trees match. Both local gates and all eight required
checks passed on the reviewed head, and the exact review was clean
with zero threads.

The CLI and TclVM were built at the actual merge, from an empty
dedicated target. The reference shells report Tcl 8.4.20, 8.5.19,
8.6.18, 9.0.5 and 9.1.0.

- C25 matches pinned tclsh for stdout, stderr and exit status in all
  30 cases. The enclosing command and nested list frame agree in
  direct and procedure errors. Tcl 8.5 validates an earlier expanded
  list before reading the next variable. Tcl 8.6 and later compile the
  two reads before list concatenation when the specialised path applies.
- C24 confirms the already-landed release dispatch. The affected
  procedure command matches all six Tcl 8.5 instructions including
  `invokeStk1 5`, and all seven Tcl 8.6 instructions including
  `invokeReplace 5 1` with `::array`.
- All 77 #2958 and 65 #3009 controls match. Five CLI probes are fresh,
  the three inherited Tcl 9.1 layouts match, and all 39 TclVM CLI and
  223 codegen tests pass.

Issue #2545 stays open for chunk 11's VM rows C181, C184 and C185 and
its remaining runtime controls.

[Merge provenance](merge.txt) · [Build](build.log) ·
[Binary hashes](binary-sha256.txt) · [Pinned shells](reference-versions.txt) ·
[C25 replay](pinned-2545.log) · [#2958 controls](pinned-2958.log) ·
[#3009 controls](pinned-3009.log) · [C24 comparison](array-for-layout.txt) ·
[Bytecode comparison](bytecode-compare.txt) · [Fresh probes](fresh-probe.json) ·
[TclVM CLI](vm-cli.log) · [Compiler suites](compiler-codegen.log) ·
[Local gates](../sync-6e04143c9/) · [Required CI](required-ci.tsv) ·
[Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3065#issuecomment-7926456362)

To repeat from the actual merge in a fresh worktree, set `AUDIT_DIR` to
the audit checkout and `TCL_REFERENCES` to the directory containing
the five pinned `tclsh<major.minor>` executables.

```sh
source scripts/dev/agent-build-env.sh
make ensure-tcl-deps ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm
for suite in 2545 3009; do
  python3 "$AUDIT_DIR/notes/3009/chunk13/replay.py" "$suite" \
    "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES"
done
python3 "$AUDIT_DIR/notes/2958/chunk13/replay-2958.py" \
  "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES" --extended
layout_receipt=$(mktemp -d)
PATH="$TCL_REFERENCES:$PATH" python3 \
  "$AUDIT_DIR/notes/2545/chunk13/sync-6e04143c9/compare-array-layout.py" \
  "$AUDIT_DIR/notes/2545/chunk13/array-for-procedure.tcl" "$layout_receipt"
cargo test --locked -p tcl-vm-cli --test top_level_e2e
cargo test --locked -p tcl-compiler --test codegen --test codegen_depth --test codegen_golden
```
