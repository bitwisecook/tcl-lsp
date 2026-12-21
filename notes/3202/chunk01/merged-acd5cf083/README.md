# #3205 clean merged replay

[PR #3205](https://github.com/bitwisecook/tcl-lsp/pull/3205) merged normally as `acd5cf0830eb0b54b9d4c3f36d87e58ff4de6364`. Its tree equals the exact reviewed `d597f1964c7e510e7f99d248f5e98e5a513d50e7` tree. The disjoint sync preserved the seven candidate files byte for byte from `c7f043702`, on which both local gates and all 553 analyser tests passed. All [eight required checks](required-checks.tsv) passed on the published head. The [exact review](https://github.com/bitwisecook/tcl-lsp/pull/3205#issuecomment-7923146492) was clean and every review thread was resolved.

The owner checked out the actual merge into a clean detached worktree with an empty isolated Cargo target. After `make ensure-bigip-control-rs`, `cargo build --locked -p tcl-cli -p tcl-lsp-server` built the two fresh binaries. All CLI and LSP probes required `--require-fresh`. The [build log](build.log), [tree and parents](identity.txt), and [binary hashes](products.sha256) identify the replay.

- §1 checks the expanded empty lambda argument and the literal control. All ten native prefix rows and six fresh LSP symbol rows passed. Tcl 8.4 rejects the expansion syntax and lacks `apply`. Tcl 8.5 through 9.1 report the missing formal for the expanded case and return `done` for the literal control. On the three TclOO profiles only the literal control outlines `W`. [Results](lambda.json) and [runner](replay-lambda.py).
- F3 matched all 15 native and LSP symbol rows on Tcl 8.6.18, 9.0.5 and 9.1.0. The nine valid definitions outline `W` and the six error cases omit it. [Symbol table](f3.tsv) and [independent runner](../../chunk06/replay.py).
- C240 matched 50 CLI profiles and 42 settled LSP diagnostics, hover and completion checks. The three replacement and three active-frame teardown profiles also agree with native Tcl. [Product results](c240-products.json.gz), [replacement controls](c240-replacement-control.json.gz), [teardown controls](c240-teardown-control.json.gz), and [runners and fixtures](../../../2994/chunk06/replay/).

To repeat §1 after building the products, from the audit checkout run `python3 notes/3202/chunk01/merged-acd5cf083/replay-lambda.py /path/to/merged/worktree /path/to/pinned/tcl/bin`. The pin directory contains `tclsh8.4`, `tclsh8.5`, `tclsh8.6`, `tclsh9.0` and `tclsh9.1` at the manifest patchlevels.

[#3202](https://github.com/bitwisecook/tcl-lsp/issues/3202) remains open for the positioned namespace-existence proof and F4 bound-script completion. The namespace checkpoint is `f561cd89c` on `codex/2.2.8-01-3202-namespaces`.
