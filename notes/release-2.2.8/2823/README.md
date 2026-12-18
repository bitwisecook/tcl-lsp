# T100 through same-frame aliases

On a clean build of `rust` at `2a6f742b1`, `tcl diag` and settled LSP miss T100 in all three [reported forms](https://github.com/bitwisecook/tcl-lsp/issues/2823). The scripts use an `upvar 0` alias, a `global` link, or absolute and relative spellings of the same root variable. All three execute `puts inbound` read from stdin under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The direct-read control produces T100 at CLI 3:6 and LSP 2:5.

A read before the input write and a read of an unrelated cell both print `clean` without T100. A clean overwrite through the other spelling also prints `clean`. It still produces T100 at CLI 5:10 and LSP 4:9 on all five profiles. All seven scripts exit 0 with empty stderr. [35 baseline comparisons](baseline.tsv)

Run the cases from the ordinary issue worktree. Set `repro` to a fixture in [repros](repros) and repeat with `release` set to `8.4`, `8.5`, `8.6`, `9.0` and `9.1`.

```sh
cargo clean
cargo build --locked -p tcl-cli -p tcl-lsp-server
probe=.claude/skills/tcl-probe/tcl_probe.py
bin="$CARGO_TARGET_DIR/debug"
python3 "$probe" diag "$repro" --tcl-bin "$bin/tcl" --dialect "tcl$release" \
  --show-suppressed --require-fresh --json
python3 "$probe" lsp diagnostics "$repro" --server-bin "$bin/tcl-lsp-server" \
  --language-id "tcl$release" --settle --require-fresh --json
printf '%s\n' 'puts inbound' | "tclsh$release" "$repro"
```

## Deferral

Deferred pending a shared per-cell reaching-write fact. `var_observability::same_frame_alias_targets` reports names that a link can observe, and `store_observers::root_frame_peers` reports root-frame spellings whose stores may be observed through a peer. Both return sets of names. The existing memory SSA groups aliases across the function and versions memory with a function-wide counter. It does not answer which write to a particular Tcl cell supplies a specific read. T100 currently consumes the reaching versions for individual SSA names.

The shared cell facts need to carry the alias binding at each program point and the writes reaching it through any peer spelling. A function-wide join would propagate the later write into the earlier-read control and retain the extra T100 after the clean overwrite. The baseline expectation that the `upvar 0` case emits T100 fails at Tcl 8.6 in the fresh CLI. The comparison table gives the expected and observed result for each surface and release.

## Merged replay: `rust` `fc403abd` (PR #3091)

Clean release build of `fc403abd`: `target/release` removed, `tcl-cli` and `tcl-lsp-server` rebuilt. The merge tree equals PR head `28f6d477`.

- [`merged-fc403abd/probe.txt`](merged-fc403abd/probe.txt): `tcl_probe.py --require-fresh`, 7 repros × Tcl 8.4–9.1, CLI and settled LSP: 35/35 match.
  - T100 on `upvar-exact`, `global-exact`, `root-exact` and `direct-taint-control`; none on `earlier-read-control` or `unrelated-cell-control`.
  - `clean-overwrite-control` still warns, as on the baseline; deferred to #3095 (C277).
- [`merged-fc403abd/alias-regression.txt`](merged-fc403abd/alias-regression.txt): `diag_follows_taint_through_a_same_frame_alias`, 79 cases × 8.4–9.1, passes.
- [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2823#issuecomment-7825752377).
