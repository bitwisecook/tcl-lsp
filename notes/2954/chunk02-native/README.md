# Native Tcl baseline for #2954

All 340 runs matched across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. Each release ran 68 cases. A fresh replay reproduced the published table byte for byte. There were 20 expected nonzero exits on Tcl 8.4.20 and 18 on each later release. The product checkout is `3cc1251deedde14edd4d6719ba40f47940fcc28e` and the audit fixture inputs are identical at `f85cf3982131e53a80d2d27b1c74d7a322e7925a` and `60794cf3249d995c50b9f635e09069be9657e945`. [Issue #2954](https://github.com/bitwisecook/tcl-lsp/issues/2954) · [Full results](results.tsv) · [Fixture provenance and SHA-256](fixture-provenance.tsv)

| Finding | Cases per pin | Native outcomes |
| --- | ---: | --- |
| C213 | 17 | Same-frame writes from earlier `eval` and `uplevel 0` allow the later scalar read and print `1 1`. The earlier scalar and array reads fail, as do the different-frame and unrelated-scalar controls. Incrementing the missing element in `x3` fails on 8.4 and prints `1 1` from 8.5 onwards. |
| C220 | 3 | Rebound `incr` prints `side` and exits 0. Builtin `incr z` fails on 8.4 and exits 0 from 8.5 onwards. Rebound `incr $absent` fails during argument substitution on every pin. |
| C222 | 4 | Namespace-local `parray` prints `local` then `1`. Standard-library `parray` prints `a(k) = v` then `1` for the defined array and errors when it is missing. The namespace-local explicit `$a` argument errors before the procedure runs. |
| C33 | 11 | The exact #2268 computed-key report prints `yes`. The known different key prints `no`. `${k}` and command-substituted matching keys print `yes` followed by a blank line in their archived `puts [p x]` fixtures. The braced literal stays absent, and the self-key variable reads fail. |
| C39 | 14 | The finite `u0` witness prints `7` then `1` with external `foo`. The no-call, late-call, unset, bypassed-branch and different-frame controls fail on `g`. The `c6` control prints `7` when its unset branch is skipped and fails on `g` when taken. The residual after-merge case prints `7` with the initial set skipped. |
| C198 | 19 | Existence checks in the archived `while` shapes complete with bound or absent names. The stdin drivers show whether the loop breaks on the first input line or consumes a blank second line first. The eager-read control prints `1` with `x` bound and fails on `x` when absent. Both self-invoking archived witnesses print `yes`. The test-host witness also prints a blank line. |

C39 uses the byte-for-byte [archived oracle](../../2335/group6/oracle.tcl), which defines `proc foo {} { set ::g 7 }` before sourcing the separate fixture. The archived [finite witness](../../2335/group6/u0.tcl) adds a break after the second read relative to the original unbounded loop. The supplemental [argument-aware oracle](supplemental/C39/oracle-with-argv.tcl) runs `c6` with its unset branch taken and the after-merge case with `argc` set to zero.

The original C198 scalar, array and condition fixtures define a procedure. Their additional invocations use [a separate driver](supplemental/C198/invoke.tcl), and [the stdin driver](supplemental/C198/invoke-stdin.tcl) supplies a nonempty line followed by a blank line and a sentinel. This gives the absent path a finite, non-EOF termination.

## Replay

Use the five pinned native shells. The recorded run provisioned them with `make ensure-tcl-deps` from the product checkout above, with worktree-local `TCL_LSP_TCL_SOURCE_PARENT` and `TCL_LSP_TCL_BIN_DIR`. If the shells are already present, run the replay directly.

```bash
audit_root=/path/to/audit-checkout
receipt_dir="$audit_root/notes/2954/chunk02-native"
export TCL_LSP_TCL_BIN_DIR=/path/to/pinned-bin
replay_dir=$(mktemp -d)
python3 "$receipt_dir/replay.py" --audit-root "$audit_root" --output-dir "$replay_dir"
cmp "$receipt_dir/results.tsv" "$replay_dir/results.tsv"
```

The replay can infer the audit root from its location in the audit tree. It checks `TCL_LSP_TCL_BIN_DIR` first and then `PATH` for `tclsh8.4` through `tclsh9.1`. It verifies each interpreter's reported patchlevel. With no `--output-dir`, it creates a fresh temporary directory and prints the path to the results table.

The replay reconstructs the inputs from the archived files and the supplemental controls, verifies all 60 fixture and driver hashes, and checks each exit status, full stdout and first stderr line. It clears `TCL_LIBRARY` and `TCLLIBPATH`, sets `LC_ALL=C`, and writes per-case command, input, stdout and stderr transcripts below `transcripts/<patchlevel>/<finding>/` in the output directory. [Replay harness](replay.py) · [Archived C213 reference](../../release-2.2.8/c213/tcl-results.json) · [Supplemental controls and drivers](supplemental)
