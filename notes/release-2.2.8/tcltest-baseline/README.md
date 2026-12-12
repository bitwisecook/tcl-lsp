# Tcltest re-check on v2.2.7

Fresh debug `tcl` and `tcl-lsp-server` were built together from `rust` `cdf9d6e100`, which contains #2917 (`0a98b0b862`). The CLI and settled LSP produced the same verdicts across Tcl 8.4, 8.5, 8.6, 9.0 and 9.1 profiles. The reference shells were Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. [Results for each profile](results.json)

| Issue | Reference Tcl behaviour | Fresh product result |
| --- | --- | --- |
| #2117 | Both original screenshots pass. The missing and two early-read controls fail with `can't read`. | Both originals are clear. The missing control warns at CLI 4:1 / LSP 3:0. Both early-read controls are silent. |
| #2912 | The test fails on `$absent`. The standalone proc control fails on `$missing`. | W210 starts at CLI 3:1 / LSP 2:0, at the test head. The proc control starts at CLI 1:20 / LSP 0:19, at `$missing`. |
| #2913 | The second test fails on `$absent` whether the first test is present or absent. | With both tests, W210 is absent and the CFG has an unseen-call marker after each test. Without the first test, W210 starts at CLI 3:1 / LSP 2:0. |
| #2914 | Every variant errors on `$absent`. | The exact repro has an unseen-call marker at CLI 4:1. W210 is absent even after removing the import or moving the declaration above it. The builtin substitution control warns at CLI 5:6 / LSP 4:5. |
| #2915 | The qualified and imported tests both fail on `$absent`. | The qualified call has no W210 and lowers as an unsupported-body barrier. The imported single-test control warns at CLI 3:1 / LSP 2:0. |

The remaining #2117, #2912, #2913 and #2915 work is deferred pending a shared projection of registry-selected scripts with ordered, source-mapped reads and bindings. The current SSA scan skips qualified structural bodies and collapses the uses it finds in imported calls to the host statement. The binding scan discards read order, so adding a known binding to that scan cannot preserve the early-read controls. Retain the `-setup` → `-body` → `-cleanup` order and branch coverage. The four [ordering controls](../../2117/ordered-body/order-controls.test) demonstrate the required behaviour. #2914 is deferred while package loading and namespace import are isolated in the binding timeline. Its no-import control still requires `tcltest` and still misses the warning on current `rust`.

GitHub showed #2117 closed by #2917 and #2912–#2915 open without assignees or associated open PRs. There were no new issues beyond #2915 at intake. The existing #2117 screenshot transcription and the five files it generated remain the source for the external repro and controls. [Reporter transcription](https://github.com/bitwisecook/tcl-lsp/issues/2117#issuecomment-7481428049) · [Archived exact files](../../2117/fresh-check)

Run from a `rust` worktree with `TCL_LSP_TCL_SOURCE_PARENT`, `TCL_LSP_TCL_BIN_DIR` and `CARGO_TARGET_DIR` pointing to the provisioned source, interpreter and build directories. Set `repro` to one file at a time to avoid letting another fixture supply workspace facts. Repeat with `profile` set to each Tcl profile above.

```sh
make ensure-tcl-deps
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
python3 "$probe" diag "$repro" --tcl-bin "$CARGO_TARGET_DIR/debug/tcl" \
  --dialect "$profile" --code W210 --require-fresh --show-suppressed --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$CARGO_TARGET_DIR/debug/tcl-lsp-server" \
  --language-id "$profile" --require-fresh --settle --json
"$CARGO_TARGET_DIR/debug/tcl" explore --show ir,cfg --text "$repro"
"$TCL_LSP_TCL_BIN_DIR/tclsh8.6" "$repro"
```

Run each #2117 witness with `tclsh path/to/run-2117.tcl "$repro"`. The wrapper supplies the omitted `someProc` and `assert` helpers. `tcltest` records failures in stdout and exits 0 in these scripts, so check its failure output as well as its exit status.
