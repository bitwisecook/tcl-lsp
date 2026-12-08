# Procedure analysis reuse

[PR #2775 shard 4](https://github.com/bitwisecook/tcl-lsp/actions/runs/48073132537/job/147501164955) passed 2,779 tests at candidate head `bc73e1513` and failed six existing LSP database reuse assertions.

| Assertion | Observed | Expected |
|---|---:|---:|
| `check_diagnostics_rerun_whole_file_on_body_edit` | 4 | 1 |
| `function_lattice_memoises_param_constant_procs` | 3 | 1 |
| `function_lattice_reused_on_body_shift` | 2 | 1 |
| `function_optimisations_reused_on_unrelated_edit` | 3 | 1 |
| `proc_summary_cascade_reused_on_unrelated_edit` | 3 | 1 |
| `taint_cascade_reused_on_unrelated_edit` | 3 | 1 |

The third assertion also failed locally at rebased head `0861f4a73`. The length-changing procedure body edit reran `function_lattice(Id(402))` and `function_lattice(Id(403))`. The test expects the unchanged procedure's result to be reused.

```sh
source /workspace/tcl-lsp-audit-tools/session-env.sh
cargo test -p tcl-lsp-db --lib tests::function_lattice_reused_on_body_shift -- --exact
```

The candidate put raw formals and bodies in the module-wide binding baseline shared by the database's per-procedure memo keys. The revision borrows the existing definitions during replay, records the identity check in the existing binding target and attaches the current calling proof to each reused CFG. The full `cargo test -p tcl-lsp-db` suite passed 146 tests with five existing ignores, including all six former failures and the edit-session memory growth assertion.

The revised compiler suite passed 10,506 tests in 69 harness sections, with six existing ignores. It ran `cargo test -p tcl-compiler --lib`, all 67 integration targets in sequential groups of up to 12 `--test` selectors, and `cargo test -p tcl-compiler --doc`. This kept disk use bounded while including the runtime and real WASM link witnesses.

The revised `cargo test -p tcl-cli` suite passed all 255 tests. The 43-case value transfer harness passed the exact #2398 product regression, C117, and the #2425 interpolation controls together.

At local head `2a87e7011c82ec2c09fd2df4b59b036b00e27509`, `make rust-check` and `make prep-pr` passed, including 30 smoke tests. The PR now points to that head. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/48086466997) and [exact-head review](https://github.com/bitwisecook/tcl-lsp/pull/2775#issuecomment-7520753231) are pending.

The rebuilt native binaries at `2a87e7011` passed [all 60 original and optimised comparisons](revised-replay.json), 12 per pinned release. The reported script printed `foo\nSHADOW\n` with empty stderr and a zero exit code on each release. Sourcing the script completed normally with the empty result (`0 {}`). The C117 check preserved `SHADOW\n` on 8.4.20 and `42\n` on 8.5.19 through 9.1.0.

```sh
source /workspace/tcl-lsp-audit-tools/session-env.sh
cargo build -p tcl-cli -p tcl-lsp-server
python3 /workspace/tcl-lsp-audit-tracker/notes/2398/session/replay.py "$PWD" "$TCL_LSP_TCL_BIN_DIR"
probe=.claude/skills/tcl-probe/tcl_probe.py
file=/tmp/tcl-audit-2398/probe/exact.tcl
python3 "$probe" diag "$file" --tcl-bin target/debug/tcl --dialect tcl8.6 --dialect tcl9.0 --require-fresh --show-suppressed --oracle --json
for release in 8.6 9.0; do
    python3 "$probe" lsp diagnostics "$file" --server-bin target/debug/tcl-lsp-server --language-id tcl"$release" --settle --require-fresh --json
done
```

[CLI](revised-diag.json) reported W113 at 1-based 3:6. Settled LSP for [Tcl 8.6](revised-lsp-8.6.json) and [Tcl 9.0](revised-lsp-9.0.json) produced one diagnostic each, highlighting `string` at 0-based 2:5–2:11. Both [binary hashes](revised-binaries.sha256) were verified after replay.

The [review receipt](https://github.com/bitwisecook/tcl-lsp/pull/2775#issuecomment-7520907719) names `2a87e7011c`. The [review summary](https://github.com/bitwisecook/tcl-lsp/pull/2775#issuecomment-7518847583) records that full commit SHA and no findings. GitHub returned no review submissions or inline threads. CI is still running for the same head.

[Revised CI shard 4](https://github.com/bitwisecook/tcl-lsp/actions/runs/48086466997/job/147548506913) passed 2,785 tests with 12 existing skips. The job log shows PASS rows 1932, 1970, 1971, 1974, 1984 and 1999 for the six reuse assertions.

[Revised CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/48086466997) completed successfully at `2a87e7011`. The PR rollup shows 32 passing checks and 17 skipped checks. While CI ran, #2776 advanced rust from `dad8f4d03` to `feebc6143`. None of the eight #2775 files overlap #2776, which also changes diagnostic consumers. `git merge-tree --write-tree origin/rust <reviewed-head>` produced `159723577e897ffef7708f9b9bb384903e2d61b4`. A local merge commit with that tree and the two exact parents is running the combined-tree checks. The reviewed product branch is unchanged.
