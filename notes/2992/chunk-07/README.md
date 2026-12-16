# #2992 ensemble diagnostics and navigation

## C242 baseline

Fresh CLI and settled LSP binaries built at rust `df34b7b46b0b44f0dd4c3923722d75fd8ec7a32b` reported two W001 diagnostics on the exact audit fixture under each profile from Tcl 8.5 through Tcl 9.1. The valid call after adding the map entry warned at CLI 11:24 and LSP 10:23. The invalid call after restoring the map warned at CLI 13:34 and LSP 12:33. The CLI positions are one-based and the LSP positions are zero-based. The regression at `2ceee5059` pins the restoration diagnostic and requires silence on successful dispatch.

The [native replay](native/receipt.md) used the five current and three archived pins. All seven ensemble-capable releases exited 0 with empty stderr. The added subcommand ran, the built-in size control returned 1 and the restored map rejected the added name. Tcl 8.4.20 rejected the unavailable namespace ensemble command.

To repeat the product replay, run from the product checkout. Set `receipt` to this directory in the audit checkout.

```bash
source scripts/dev/agent-build-env.sh
make ensure-bigip-control-rs
cargo build --locked -p tcl-cli -p tcl-lsp-server --bin tcl --bin tcl-lsp-server
python3 "$receipt/run-c242.py" "$receipt/native/builtin-dict-ensemble.tcl" "$receipt/replay" red
```

[Fresh CLI output](baseline-c242/cli.json) · [Tcl 8.5 LSP](baseline-c242/lsp-tcl8.5.json) · [Tcl 8.6 LSP](baseline-c242/lsp-tcl8.6.json) · [Tcl 9.0 LSP](baseline-c242/lsp-tcl9.0.json) · [Tcl 9.1 LSP](baseline-c242/lsp-tcl9.1.json)
