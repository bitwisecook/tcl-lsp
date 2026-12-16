# Native Tcl baseline for #2960 (C10)

All ten runs matched across Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. The fixture copies match both the working files and the Git blobs in audit checkout `6554a8b2fa6177f963773d438f1f8a0f4ba75f53`. [Results](results.tsv) · [Fixture hashes](fixture-sha256.txt) · [Archived group 6 analysis](../../2576/group6/README.md)

| Fixture | Native result on each pin |
| --- | --- |
| [a3.tcl](a3.tcl) | `ldset {opts}` leaves `msg` unset on the empty-input path. The first call prints `some text` and the second fails at `return $msg` on source line 18. Stderr starts with `can't read "msg": no such variable`. Exit 1. |
| [a0.tcl](a0.tcl) | `ldset {opts msg}` also creates `msg`. The first call prints `some text` and the empty-input call prints a blank line. Empty stderr, exit 0. |

The original files are `notes/2576/group6/a3.tcl` (Git blob `8698a590b64f8242cf7bb86c1a7adb4c18ceb912`) and `notes/2576/group6/a0.tcl` (Git blob `2958c227c1a36ddb25466c6e7de0d821807ac8c3`). Their only source difference is the list passed to `ldset`.

## Replay

Use the manifest-pinned native Tcl interpreters provisioned by the product checkout's `make ensure-tcl-deps`. The replay verifies both fixture hashes and each interpreter's reported patchlevel before checking the results. It finds `tclsh8.4` through `tclsh9.1` in `TCL_LSP_TCL_BIN_DIR` or on `PATH`.

```bash
receipt_dir=/path/to/chunk02-native
export TCL_LSP_TCL_BIN_DIR=/path/to/pinned-bin
replay_dir=$(mktemp -d)
python3 "$receipt_dir/replay.py" --output-dir "$replay_dir"
cmp "$receipt_dir/results.tsv" "$replay_dir/results.tsv"
```

The replay runs each original script directly and saves its command, stdout, stderr and exit status under the corresponding patchlevel in the output directory. With no `--output-dir`, it creates a fresh temporary directory. [Replay harness](replay.py)
