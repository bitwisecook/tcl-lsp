# Replay the native Tcl baseline

The archived run used product checkout `3cc1251deedde14edd4d6719ba40f47940fcc28e` and audit fixtures from `f85cf3982131e53a80d2d27b1c74d7a322e7925a`. Start in the product checkout. Set `audit_root` to the audit checkout and `receipt_dir` to the directory containing this file.

```bash
product_root="$PWD"
audit_root=/path/to/audit-checkout
receipt_dir="$audit_root/notes/release-2.2.8/tcltest-baseline/native"

source scripts/dev/agent-build-env.sh
export TCL_LSP_TCL_SOURCE_PARENT="$product_root/tmp/native-sources"
export TCL_LSP_TCL_BIN_DIR="$product_root/tmp/native-bin"
mkdir -p "$TCL_LSP_TCL_SOURCE_PARENT" "$TCL_LSP_TCL_BIN_DIR"
make ensure-tcl-deps

python3 "$receipt_dir/replay.py" \
  --repo-root "$product_root" \
  --audit-root "$audit_root" \
  --output-dir "$product_root/tmp/tcltest-native-replay"
cmp "$receipt_dir/results-all.tsv" "$product_root/tmp/tcltest-native-replay/results.tsv"
```

If the exact shells are already installed, run the replay directly. The harness prefers executables in `TCL_LSP_TCL_BIN_DIR` and can also find `tclsh8.4` through `tclsh9.1` on `PATH`. It checks each shell's reported patchlevel before using it. When omitted, `--repo-root` is inferred from the current directory or harness location, and `--audit-root` is inferred from the harness location or current directory. `--output-dir` accepts a new or empty directory and defaults to a fresh temporary directory. Positional release lines such as `8.6 9.0` select a subset.

Each fixture starts a new native process with `TCL_LIBRARY` and `TCLLIBPATH` cleared and `LC_ALL=C`. The harness writes `results.tsv`, fixture hashes, executable hashes and per-pin command, stdout and stderr transcripts. The tcltest cases report their failures in stdout and exit zero. The standalone proc reports its expected failure in stderr and exits one. [Recorded results](results-all.tsv) · [Replay harness](replay.py) · [Original #2117 wrapper](../run-2117.tcl)
