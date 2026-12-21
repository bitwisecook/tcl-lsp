# #2984 C89 and P51 clean merged replay

[PR #3067](https://github.com/bitwisecook/tcl-lsp/pull/3067) merged at
`1f5eb3ea69b2d73e6ed6fcabcc183b64bcf6463f`. The first parent is
`6e5ae1c5f7a00fb54a97c923b267d56e8ca83720` and the second parent is
reviewed `84af8638c499ef5ef8a0716b89dfe3ab9e5c2d48`. The merge and
reviewed trees match. Both local gates passed on the overlapping
`e92bbb4d7` sync and carry through the disjoint #3065 sync under Q05.5.
All eight required checks passed on the exact published head.

The CLI, TclVM and standalone runner were built at the actual merge,
from an empty dedicated target. The reference shells report Tcl 8.4.20,
8.5.19, 8.6.18, 9.0.5 and 9.1.0.

- C89 validates handler variable lists before the body or `finally`.
  Fresh TclVM matched all eleven pinned malformed-handler and control
  runs. All 60 compiled exception and cancellation comparisons matched
  stdout, stderr and exit status in the two fresh runtimes. Both
  focused runtime regressions pass.
- P51 retains the checked handler plan and decoded variable names
  through compilation eligibility and local allocation. The typed
  registry, bytecode and error-control tests pass. Earlier paired
  measurements vary by release and mode.
- All 77 #2958 and 30 #2545 inherited controls match. All five CLI
  probes are fresh, and all 112 TclVM command-control, 13 standalone
  error, 23 compiler control-flow and one typed registry tests pass.

[Merge provenance](merge.txt) · [CLI and TclVM build](build.log) ·
[Standalone build](standalone-build.log) · [Binary hashes](binary-sha256.txt) ·
[Pinned shell versions](reference-versions.txt) · [C89 replay](pinned.log) ·
[Compiled exception replay](compiled-controls.log) ·
[#2958 controls](pinned-2958.log) · [#2545 controls](pinned-2545.log) ·
[Fresh probes](fresh-probe.json) · [TclVM tests](vm-focused.log) ·
[Standalone tests](runtime-focused.log) · [Compiler tests](compiler-focused.log) ·
[Typed registry test](registry-focused.log) · [Exact CI](required-ci.tsv) ·
[Local gates](../sync-e92bbb4d7/) · [Exact review](https://github.com/bitwisecook/tcl-lsp/pull/3067#issuecomment-7927437394)

To repeat from the actual merge in a clean worktree, set `AUDIT_DIR`
to the audit checkout and `TCL_REFERENCES` to the directory containing
the pins as `tclsh<major.minor>` executables.

```sh
source scripts/dev/agent-build-env.sh
make ensure-tcl-deps ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-vm-cli --bin tcl --bin tclvm
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
python3 "$AUDIT_DIR/notes/3009/chunk13/replay.py" C89 \
  "$CARGO_TARGET_DIR/debug/tclvm" --reference "$TCL_REFERENCES"
python3 "$AUDIT_DIR/notes/C89/chunk13/replay-compiled-controls.py" \
  "$TCL_REFERENCES" "$CARGO_TARGET_DIR/debug/tclvm" \
  "$CARGO_TARGET_DIR/debug/examples/run_script" \
  "$AUDIT_DIR/notes/3027/review/interp-cancel-eval-controls.tcl"
cargo test --locked -p tcl-vm --test cmd_control_e2e
cargo test --locked --manifest-path runtime/rust/Cargo.toml --lib cmd_error::tests
cargo test --locked -p tcl-compiler --lib codegen::control_flow::tests
cargo test --locked -p tcl-registry --lib typed_control_arms_are_registry_owned
```
