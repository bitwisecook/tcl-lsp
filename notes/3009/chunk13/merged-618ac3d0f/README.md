# #3009 clean merged replay

[PR #3064](https://github.com/bitwisecook/tcl-lsp/pull/3064) merged at
`618ac3d0f859f8ac98b3b7843ce65d350b04294a` after both local gates,
all eight required CI checks and clean code review on
`a89d42c564e48851a8d3778c397c363feac23860`. The merge's first parent is
`35d94bd546d12023b53b0e4f54fdda9d1dfef6e6` and its tree is identical to
the reviewed head. The runtime and CLI were built in an empty isolated
target at the actual merge. The reference shells report Tcl 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0.

- TclVM matched stdout, stderr and exit status in all 65 pinned runs.
  These cover folded and dynamic errors, nested replay, retained
  earlier words, the original foreach and the inline while continuation.
- The freshly built CLI passed its probe in all five profiles. All 17
  compile-verb cases pass, including Tcl 9.1 operand widths, wide jump
  targets, empty next-clause padding and deterministic foreach labels.
- All 12 procedure-marker comparisons match the pinned Tcl shells. The
  live bytecode comparison matched all 9, 15 and 21 Tcl 9.1 instructions
  for append-scalar, while-simple and for-loop. The full comparison
  retains the older-release corpus differences outside these rows.
- The seven error-info and two release-running TclVM regressions passed.

[Binary hashes](binary-sha256.txt) · [TclVM replay](pinned.log) ·
[CLI freshness](fresh-probe.json) · [Bytecode comparison](bytecode-compare.txt) ·
[Procedure markers](procedure-markers.txt) · [CLI tests](compile-verbs.log) ·
[VM tests](vm-focused.log) · [Required CI](required-ci.tsv) ·
[Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3064#issuecomment-7920965278)

To repeat the runtime replay in a clean checkout of the merge, set
`AUDIT_DIR` to the audit checkout and `TCL_REFERENCES` to the directory
containing the manifest-pinned `tclsh<major.minor>` executables.

```sh
source scripts/dev/agent-build-env.sh
make ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm
python3 "$AUDIT_DIR/notes/3009/chunk13/replay.py" 3009 \
  "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES"
cargo test --locked -p tcl-cli --test compile_verbs
cargo test --locked -p tcl-vm --test error_info_text_e2e --test release_running_bytecode_e2e
```

[Layout inputs](../layout.tcl) · [Candidate local gates and replay](../sync-a89d42c56/)
