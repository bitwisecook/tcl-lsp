# #2183: parse failure inside [...] reported at the bracket

The fix landed in group 11's #2817 for #2172 (merge commit 41517638b2). This group made no separate product change.

Verified on rust a8a83f3dcb (`git merge-base --is-ancestor 41517638b2 HEAD`): built `cargo build -p tcl-vm-cli` and compared `repro.tcl` with `vmcmp` against tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0. All five match on stdout, stderr and exit status (`vmcmp-rust-a8a83f3dcb.txt`).

Regression coverage on rust: the `parse_error_frames.tcl/.expect` parity vector (`idx-quote` covers the `$arr(...)` shape) and `cmd_control_e2e.rs`.

Closed as completed with the evidence comment: https://github.com/bitwisecook/tcl-lsp/issues/2183#issuecomment-7551968105
