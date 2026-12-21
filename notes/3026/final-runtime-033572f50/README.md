# Array release controls on the final runtime merge

A clean detached checkout of `033572f50c298ed5e0fb90f63aa8b43221aa874e`
repeated the #3026 controls after the last marked runtime merge. Fresh
TclVM and standalone products matched all 96 stdout, stderr and exit
status comparisons across eight Tcl releases. The same checkout passed
ten freshness-checked CLI runs with their native oracles and both
settled LSP probes. The [runtime matrix](engine.json) includes search
completion, retired handle rejection, statistics and the committed
search lifecycle regression. [CLI](cli.json) ·
[LSP search](lsp-array-search-members.json) ·
[LSP statistics](lsp-array-statistics.json) ·
[Product digests](products.sha256)

The build began with an empty isolated target from
`scripts/dev/agent-build-env.sh` and the pinned BIG-IP dependencies.
The standalone runner used libtommath from the Tcl 9.0.5 source build.
The product worktree was clean after testing.

```bash
source scripts/dev/agent-build-env.sh
make ensure-bigip-control-rs
cargo build --locked -p tcl-vm-cli -p tcl-cli -p tcl-lsp-server
cargo build --locked --manifest-path runtime/rust/Cargo.toml --example run_script

controls="$AUDIT/notes/2936/controls"
python3 "$AUDIT/notes/3013/chunk-11/replay.py" . "$PINNED_TCL" "$ARCHIVED_TCL" /tmp/3026-final-runtime.json \
    --fixture "$controls/array-search-members.tcl" \
    --fixture "$controls/array-statistics.tcl" \
    --fixture rust/tcl-vm/tests/data/tclsh_parity/array_search_lifecycle.tcl
```

`PINNED_TCL` contains the five manifest Tcl shells. `ARCHIVED_TCL`
contains the archived 8.6.16, 9.0.4 and 9.1b0 source builds. This is the
chunk 11 release-scope supplement for the steward’s final RC replay.
