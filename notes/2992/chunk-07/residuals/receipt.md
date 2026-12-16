# #2992 residual handoff

The fixtures are byte-for-byte copies from the group 14 audit at `2b8cbf45828fe6d459bcd19607a091d7ee386bb0`. `fixtures.json` records their original paths and SHA-256 values. `audit-findings.json` contains the exact historical entries for C202, C203, C209, and C210. Each LSP case has its own workspace directory.

## Native results

Each outcome below was identical on Tcl 8.5.19, 8.6.18, 9.0.5, and 9.1.0. Successful fixtures exited 0 with empty stderr. Negative fixtures exited 1 with empty stdout and `unknown subcommand "NAME": namespace ::tool does not export any commands` as the first stderr line.

| Residual | Fixture paths under `fixtures/` | Native result |
| --- | --- | --- |
| C202 | `C202/export/a.tcl` then `b.tcl`, and `C202/map/a.tcl` then `b.tcl` | `w\n` for both ordered source pairs |
| C202 | `C202/export-renamed/a-renamed.tcl` then `b-renamed.tcl` | Unknown subcommand `job` |
| C203 | `C203/original/loadorder.tcl` | `w\n` |
| C203 | `C203/renamed/loadorder-renamed.tcl` | Unknown subcommand `job` |
| C209 | `C209/original/ctl.tcl` and `C209/global-control/gc.tcl` | `1\n` |
| C209 | `C209/proc-renamed/ctl-procrenamed.tcl` | Unknown subcommand `work` |
| C209 | `C209/both-renamed/ctl-job.tcl` and `C209/global-control-renamed/gc-job.tcl` | Unknown subcommand `job` |
| C209 | `test.tcl` and `test-job.tcl` under `body-export` / `body-export-renamed`, and `g.tcl` and `g-job.tcl` under `global-body-export` / `global-body-export-renamed` | `1\n` for all four extra body-export controls |
| C210 | `C210/original/reset.tcl` and `C210/control/control.tcl` | `1\n` |
| C210 | `C210/renamed/reset-renamed.tcl` | Unknown subcommand `job` |

Run `python3 "$bundle/replay-native.py"` with `TCL_LSP_TCL_BIN_DIR` set to the current pinned Tcl bin directory to recapture all 68 native runs. [Exact invocations, stdout, stderr and status](native-results.json)

## LSP positions and expected resolutions

All locations below are zero-based UTF-16. Each listed position is the start of `work`, whose range spans four columns. The C202 definition request uses historical cursor `b.tcl` `0:12`, inside the range starting at `0:11`.

| Residual | Declaration | Call | Historical audit result |
| --- | --- | --- | --- |
| C202 export | `a.tcl` `1:9` | `b.tcl` `0:11` | Declaration-only references, zero definition targets at the call. Rename to `job` from the declaration changed only `a.tcl`. Rename from the call returned `NO_EDITS`. |
| C202 map | `a.tcl` `1:9` | `b.tcl` `0:11` | Call missing from references with explicit `-map`. The map key starts at `a.tcl` `3:36`, while the tail of `::tool::work` starts at `3:49`. |
| C203 | `loadorder.tcl` `2:9` | `loadorder.tcl` `0:20` | Rename to `worker` edited only the declaration. |
| C209 | `ctl.tcl` `1:9` | `ctl.tcl` `5:26` | Rename to `job` edited only the declaration. The global-proc control `gc.tcl` resolves its call at `5:20`. |
| C210 | `reset.tcl` `1:9` | `reset.tcl` `6:11` | Declaration-only references, zero definition targets, and only the declaration renamed to `worker`. The plain control `control.tcl` resolves its call at `5:11`. |

A resolved call should navigate to the listed declaration and appear among its references. The safe `worker` rename preserves `wo*` in the export-driven fixtures and should include the call. The `job` probes exercise the original unsafe rename cases. The explicit `-map` can have an independent public key and target, so compare navigation for that case without inferring which names a proc rename should change.

## Fresh product probe commands

Run in the product worktree with its fresh Rust server. `run-lsp.sh` records one JSON and stderr file per request, checks freshness, and explicitly opens both C202 files. The probe waits for the workspace scan before opening the documents. It defaults to `tcl9.0`. Pass another dialect and optional output directory as arguments 2 and 3.

```bash
# Set bundle to this receipt's directory in the audit checkout.
bash "$bundle/run-lsp.sh" "$PWD/target/debug/tcl-lsp-server" tcl9.0
PRINT_PROBES=1 bash "$bundle/run-lsp.sh" "$PWD/target/debug/tcl-lsp-server" tcl9.0
```

The probe arguments and coordinates were checked against the fresh Tcl 9.0 LSP. See [the captured results and handoff](README.md).
