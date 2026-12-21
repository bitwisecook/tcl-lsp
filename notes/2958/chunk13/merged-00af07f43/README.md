# #2958 clean merged replay

[PR #3212](https://github.com/bitwisecook/tcl-lsp/pull/3212) merged at
`00af07f43983b3ff9b339ca98d23cbb5cccb86af`. The first parent is
`acd5cf0830eb0b54b9d4c3f36d87e58ff4de6364`, and the second parent is the
reviewed head `c32a65d148e26226592e12a9ed1af72ac4112ed0`. The merge and
reviewed head have the same tree. Both local gates passed before the
disjoint #3205 sync under Q05.5. All eight required checks passed on the
published head, the exact review was clean and both earlier threads
were resolved.

The CLI and TclVM were built at the actual merge in a detached clean
worktree with an empty dedicated Cargo target. The reference interpreters
reported Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

- The fresh TclVM matched the pinned shells' stdout, stderr and exit
  status in all 77 #2958 comparisons and 65 inherited #3064 controls.
  Coverage includes catch-body local stores in value and condition
  positions, statement and value list forms, dynamic and quoted indexes,
  unbraced expressions, command rebinding and suspension and resumption.
- Five CLI probes passed the freshness check. The bytecode comparison
  records the live list and expression samples across all five releases
  and verifies the exact three retained Tcl 9.1 layouts. The focused
  compiler and CLI tests exercise the local catch slots, list opcode
  selection and `exprStk` witnesses.
- All 223 compiler codegen, 18 CLI compile-verb and 37 TclVM CLI cases
  passed, along with nine inherited TclVM cases and the typed list-index
  error regression.

[Build](build.log) · [Merge and parent SHAs](merge.txt) ·
[Binary hashes](binary-sha256.txt) · [Pinned shell versions](reference-versions.txt) ·
[#2958 runtime replay](pinned-2958.log) · [#3064 replay](pinned-3009.log) ·
[Fresh probes](fresh-probe.json) · [Bytecode comparison](bytecode-compare.txt) ·
[Compiler suites](compiler-codegen.log) · [CLI compile verbs](compile-verbs.log) ·
[TclVM CLI](vm-cli.log) · [Inherited VM tests](vm-3009.log) ·
[Typed list-index error](vm-index-error.log) ·
[Local gate logs](../sync-2d7d7ff65/) · [Required CI](required-ci.tsv) ·
[Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3212#issuecomment-7924900017)

To repeat the runtime comparison, build from the merge in a fresh
worktree and set `AUDIT_DIR` to the audit checkout and `TCL_REFERENCES`
to the directory containing the executable pinned `tclsh<major.minor>`
wrappers.

```sh
source scripts/dev/agent-build-env.sh
make ensure-tcl-deps ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm
python3 "$AUDIT_DIR/notes/2958/chunk13/replay-2958.py" \
  "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES" --extended
python3 "$AUDIT_DIR/notes/3009/chunk13/replay.py" 3009 \
  "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES"
cargo test --locked -p tcl-compiler --test codegen --test codegen_depth --test codegen_golden
cargo test --locked -p tcl-cli --test compile_verbs
cargo test --locked -p tcl-vm-cli --test top_level_e2e
cargo test --locked -p tcl-vm --test error_info_text_e2e --test release_running_bytecode_e2e
cargo test --locked -p tcl-vm --test run_script compiled_lindex_keeps_its_error_code
```
