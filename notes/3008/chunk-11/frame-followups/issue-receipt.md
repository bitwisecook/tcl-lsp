The scoped chunk 11 candidate passes the archived C106 direct-file and explicit-source frame controls on the supported C Tcl releases. The integrated eight-release receipt includes those passing frames along with the script-name, source-error and unknown-handler controls.

Three additional C106 cases still differ on fresh TclVM `ba3449fb4` against pinned Tcl 8.6.18, 9.0.5 and 9.1.0.

- Command-token owner. A running procedure that renames itself should report the new `proc` name. A running procedure that deletes itself should omit `proc`. TclVM retains the original names.
- Bytecode-frame owner. Literal compiled `try` and `subst` each show depth 2 and type `source` in Tcl. TclVM shows depth 3 and type `eval`.
- Interp-switch owner. A child interpreter that evaluates a literal procedure definition from a file reports `source 2 child-source.tcl` in Tcl. TclVM reports `proc 1 {}`.

The steward confirmed the scoped post-RC PR can proceed while these three owner paths remain separate. This issue will stay open after the scoped PR’s merge replay.

[Each repro and its exact stdout, stderr and status](https://github.com/bitwisecook/tcl-lsp/tree/cfbd67b73/notes/3008/chunk-11/frame-followups) · [Passing frame and runtime controls](https://github.com/bitwisecook/tcl-lsp/tree/0bb08b02d/notes/3008/chunk-11)
