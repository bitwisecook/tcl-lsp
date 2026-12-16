# #2177 runtime replay

The source builds of Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 came from `make ensure-tcl-deps`. The two [historical builds](../../release-2.2.8/reference-toolchains.md) used the archived manifests through the same target. All runs used `LC_ALL=C.UTF-8` and `LANG=C.UTF-8`.

Fresh TclVM and standalone builds at `2ecf049ad298577b935e6de13dbcb55c83ddc4e9` disagreed with the five current pins on C22 and C64. Both rejected `case` on 8.4–8.6 and reported `0 1` for the whole-range equality and ordering on 8.4/8.5, where C Tcl reported `1 0`. The C63 numeric start at 2 in `a𝄞b` already matched. The hex results were `61c3b05ac284c29e62` on 8.4/8.5, `61eda0b45a62` on 8.6 and `61f09d849e5a` on 9.0/9.1. [Baseline transcripts](baseline.jsonl)

The fail-first fixture and native expectations are at `d1b1c1cd9` on [the chunk branch](https://github.com/bitwisecook/tcl-lsp/tree/codex/2.2.8-12-2177/rust/tcl-vm/tests/data/tclsh_parity). The first candidate at `1c222b0f7` matched all 98 file-mode comparisons against the seven pins. The Tcl 9 `case` control compares error identity, stdout and exit status, since the launchers render the stack differently.

The TclVM file and stdin parity suite and the standalone file parity suite passed. Both products also matched all 90 capture-and-replacement rows in the five current pins. [Full runtime results](runtime-candidate.jsonl) [Capture fixture](c63-captures.tcl)

The release-less optimiser previously folded `regsub -start 2147483648 . abc X` to `abc`. On Tcl 8.4–8.6 the same command prints `Xbc`, since the index wraps negative and is reset to zero. The test at `ab9d65635` keeps the oversized operand and still folds `-start 1` to `aXc`. Both release-less and corresponding-release output preserved stdout, stderr and exit status in all 14 native comparisons. [Optimiser fixture](optimiser-offset.tcl) [Before/after results](optimiser-candidate.jsonl)

Both local gates passed at `56f563db8`, including all 30 smoke tests. The standalone runtime suite passed 1,059 tests. The multi-crate Rust run reached two failures in the independent CLI issue-report tests for outside-workspace edges. Fresh CLI binaries from `2ecf049ad` and `56f563db8` both return a null reason for the same two reports under automatic root discovery in Cloud. Explicit `--root .` returns `outsideWorkspace` in both builds. [Baseline and control](report-baseline-control.json) [Chunk 15 report evidence](../../2593/chunk15/README.md)

[PR #3049](https://github.com/bitwisecook/tcl-lsp/pull/3049) targets `rust` from `1087e1f89`, which merges `32922c361`. Both local gates passed again on that exact head, with 30 smoke tests. The targeted registry, iRule-test, TclVM, regex and shared command Rust suites passed 1,662 tests.


The first CI run failed a registry invariant that used Tcl 9.0 as its inventory of builtins. The test now checks all supported releases and retains the backing requirement for release-appropriate core builtins such as Tcl 8 `case`. The updated registry suite passed all 43 tests. Both local gates also passed at `27b3e1bb0fe8b40d1db9ad848a725f90daf40067`, including all 30 smokes. The two issue-report tests that differ under Cloud root discovery passed in GitHub CI. [First CI run](https://github.com/bitwisecook/tcl-lsp/actions/runs/49817609797) [Exact-head CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/49828031139)

Fresh builds at `27b3e1bb0` matched all 112 runtime file comparisons and 14 native optimiser comparisons. The diagnostic probe reported a fresh CLI and five successful release runs with no warnings. Codex re-review completed on that head with zero findings. [Freshness receipt](candidate-probe-27b3.json) [Review receipt](https://github.com/bitwisecook/tcl-lsp/pull/3049#issuecomment-7775416072)

## Merged verification

[PR #3049](https://github.com/bitwisecook/tcl-lsp/pull/3049) merged into `rust` at `b5e92b192f2f1cba8001550f5f19ce4aa6bc09ca` after green exact-head CI and a clean review. A detached worktree and a new Cargo target produced the CLI, TclVM and standalone runner. All 112 runtime file comparisons and 14 native optimiser comparisons passed on the seven pinned Tcl builds. The CLI probe reported a fresh binary and exited successfully in all five dialects. [Runtime and optimiser replay](merge-replay.jsonl) [Freshness receipt](merge-probe.json) [Binary digests](merge-binary-hashes.txt) [Issue evidence](https://github.com/bitwisecook/tcl-lsp/issues/2177#issuecomment-7776849393)

The archived original report matches across all releases. On Tcl 8.4 both commands reject `-start end-1`. Tcl 8.6 selects the last character, `c`, and its regsub result is `abX`. Past-end empty regexp matching reports `{5 4}` and the corresponding regsub leaves `abcd`. Full-range equality and ordering match on both engines. The supplementary capture bytes match the existing release-specific controls. `case` selects the matching arm on all three Tcl 8 pins. All four Tcl 9 builds agree on its error identity and exit status. The raw traces retain launcher-specific stack output.

## Commands

From the product worktree, set the shell directory to the workspace-local Tcl binaries and run the builds in sequence.

```sh
source scripts/dev/agent-build-env.sh
export TCL_LSP_TCL_BIN_DIR="$PWD/tmp/tcl-bin"
export PATH="$TCL_LSP_TCL_BIN_DIR:$PATH"
make ensure-tcl-deps
export TCL_TOMMATH_DIR="$PWD/tmp/tcl9.0.5/libtommath"
cargo build --locked -p tcl-vm-cli -p tcl-cli
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script
python3 .claude/skills/tcl-probe/tcl_probe.py diag --require-fresh --show-suppressed \
  --tcl-bin target/debug/tcl --dialect tcl8.4 --dialect tcl8.5 --dialect tcl8.6 \
  --dialect tcl9.0 --dialect tcl9.1 tmp/2177-reference/reported-character-indices.tcl
python3 "$AUDIT_WORKTREE/notes/2177/chunk-12/replay.py" "$PWD"
```

The replay uses all six archived issue scripts, the new parity vector, the C63 capture controls and both release-less and corresponding-release CLI rewrites. Place the builds named by the historical manifests at `tmp/2177-reference/historical-9.0/bin/tclsh9.0` and `tmp/2177-reference/historical-9.1/bin/tclsh9.1` in the product worktree.
