# C242 and C6 on merged rust

[PR #3061](https://github.com/bitwisecook/tcl-lsp/pull/3061) merged at `e77f5a89bcf1e911582c102d67c0fa2f3518fbc6`, with `5f2833b855e537b7b731caa0bee8540f604ac757` as the base and `a431f00011743020615ab554bad573388ea8b1ca` as the reviewed head. All eight required checks and exact-head review passed. [CI](https://github.com/bitwisecook/tcl-lsp/actions/runs/50299307609) · [Review](https://github.com/bitwisecook/tcl-lsp/pull/3061#issuecomment-7780647681) · [Issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2992#issuecomment-7842063838)

The replay began with an empty isolated Cargo target on the merge commit and built `tcl` and `tcl-lsp-server`. `tcl_probe.py --require-fresh` verified four exact CLI and settled LSP pairs and 13 additional pairs. The exact added `dict` key is accepted. W001 appears on the restored call at one-based CLI 13:34 and zero-based LSP 12:33 on every ensemble-capable profile. The Tcl 8.4 control reports W002. [Build and binary hashes](build-info.txt) · [Exact probes](exact.txt) · [Controls](controls.txt)

The seven ensemble-capable native pins (8.5.19, 8.6.16, 8.6.18, 9.0.4, 9.0.5, 9.1b0 and 9.1.0) all exited 0 with identical stdout and empty stderr on the exact witness. Tcl 8.4.20 rejected `namespace ensemble`. The native controls cover map queries, explicit restrictions, expansion, abbreviated options, parameters, redirected and opaque maps, backing bindings and nested restoration. [Pin results](native.txt) · [Raw native output](native/) · [Additional native controls](native-controls.tsv)

C6 uses the merged #2811 rename guard. Across Tcl 8.5–9.1 each `wo*` probe refused `work` to `job`. The allowed `worker` and literal `job` transformations kept the native exit status, stdout and stderr on all seven supported releases. [Rename output](rename.txt) · [Edit captures](rename/)

All 24 settled definition, references and rename requests for C202, C203, C209 and C210 reproduced the prior navigation results on the fresh merged server. #2992 stays open for those four findings. [Merged residual results](residuals.tsv) · [Raw LSP results](residuals/) · [Residual fixtures and handoff](../residuals/README.md)

Both prerequisites also passed clean merged replays. [Standalone runtime #3182](../merged-runtime/README.md) · [Wasmtime 51.0.2 #3187](../wasmtime-prerequisite/README.md) · [Portable replay bundle](../handoff/README.md)
