# Native Tcl baseline for #2658 (C3)

All 75 runs matched the recorded outcomes. The replay used 15 scripts on Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The archive was read at `d218b411bb98e6bae16f4713fa6fc9362ab962d0`. [Native results and exit statuses](results.tsv) · [Fixture provenance and SHA-256](fixture-provenance.tsv) · [Audit contract](../current-owner-contract.md)

| Fixture | Tcl 8.4.20 | Tcl 8.5.19, 8.6.18, 9.0.5 and 9.1.0 |
| --- | --- | --- |
| [Safe order](fixtures/safe.tcl) | Prints `7 7`, exit 0 | Same |
| [Reverse](fixtures/reverse.tcl), [earlier by-name getter](fixtures/earlier-getter.tcl), [mixed reads](fixtures/mixed-read-order.tcl), [setter RHS](fixtures/getter-rhs.tcl), [other frame](fixtures/other-frame.tcl), [rebound `upvar`](fixtures/rebound-upvar.tcl), [protected body](fixtures/protected-body.tcl) | Missing `target`, no stdout, exit 1 | Same |
| [Rebound `set`](fixtures/rebound-set.tcl) | Prints `7 7`, exit 0 | Missing `target`, no stdout, exit 1 |
| [Variable write trace](fixtures/variable-write-trace-alias.tcl) | Prints `setter returned`, then missing `target`, exit 1 | Same |
| [Nested execution trace](fixtures/nested-execution-trace.tcl) and [prefixed execution trace](fixtures/prefixed-execution-trace.tcl) | Prints `setter returned` and `7 {} 7`, exit 0 | Prints `setter returned`, then missing `target`, exit 1 |
| [Expansion of inert text](fixtures/expanded-inert-text.tcl) | `extra characters after close-brace`, no stdout, exit 1 | Missing `target`, no stdout, exit 1 |
| [Dynamic setter after rebinding](fixtures/rebound-dispatched-set.tcl) | Missing `target`, no stdout, exit 1 | Same |
| [Dynamic setter under an execution trace](fixtures/execution-trace-dispatched-set.tcl) | Prints `setter returned`, then missing `target`, exit 1 | Same |

A missing `target` result means stderr starts with `can't read "target": no such variable`. For the execution-trace and rebound-`set` controls, the 8.4 difference follows the spelling of the setter in the running procedure. Changing `[set alias 7]` to `[[list set] alias 7]` makes the replacement or trace take effect on every pin. Both trace APIs are present on every pin, and the variable write trace runs on the literal setter in 8.4. The observed execution difference is consistent with Tcl 8.5's `INST_START_CMD` check of the compilation epoch at command entry in running bytecode. Tcl 8.4 increments the epoch on execution-trace registration and has no `INST_START_CMD` instruction. [Tcl 8.4 trace registration](https://github.com/tcltk/tcl/blob/core-8-4-20/generic/tclCmdMZ.c#L4022-L4035) · [Tcl 8.5 command entry](https://github.com/tcltk/tcl/blob/core-8-5-19/generic/tclExecute.c#L2084-L2112)

`safe`, `reverse` and `earlier-getter` are the exact expanded Rust fixture strings from the staged CLI patch. `mixed-read-order`, `getter-rhs`, `other-frame` and `variable-write-trace-alias` are byte-for-byte copies of archived Tcl files. `rebound-set` is the fourth exact staged control in `additional-c3-controls.patch`. The rebound `upvar` and two execution-trace witnesses were reconstructed from their audit descriptions. The protected and expanded cases wrap exact staged argument fragments. The two dynamic setter cases are supplemental release controls. [Staged CLI test](../../../patches/2658/test-first.patch) · [Additional staged controls](../ordered-recovery/additional-c3-controls.patch)

## Replay

Use the native interpreters provisioned by the product checkout's `make ensure-tcl-deps`. The replay checks every fixture hash, Tcl patchlevel and trace API before it records case output.

```bash
receipt_dir=/path/to/chunk02-native
export TCL_LSP_TCL_BIN_DIR=/path/to/pinned-bin
replay_dir=$(mktemp -d)
python3 "$receipt_dir/replay.py" --output-dir "$replay_dir"
cmp "$receipt_dir/results.tsv" "$replay_dir/results.tsv"
```

The replay executes each fixture in a fresh Tcl process and saves its command, stdout, stderr and exit status under that patchlevel. It can also find the versioned shells on `PATH`. With no `--output-dir`, it creates a fresh temporary directory. [Replay harness](replay.py)
