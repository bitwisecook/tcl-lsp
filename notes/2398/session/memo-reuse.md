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
