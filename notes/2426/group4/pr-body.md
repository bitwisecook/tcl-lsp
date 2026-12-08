## Summary

Fixes #2426.

- Three consumers recovered the unknown command's name by parsing the W123 message: `cross_file_calls::w123_command_name`, `tcl_lsp_db::w123_command` and `var_command::extract_quoted_word`. Each took the text between the first two apostrophes. For `Unknown command 'it's'` that gave `it`. With `crossFileResolution` on, a workspace `proc it` then suppressed the W123 for `it's`, which every pinned Tcl rejects with `invalid command name "it's"`.
- The analyser's two W123 producers now attach a typed `DiagnosticSubject` (`UnresolvedCommand` or `UnresolvedMathFunction`) holding the name as parsed. The message is presentation only.
- All three parsers are deleted. The project tier, server package and auto-load refinement, `tcl_lsp_db` cross-file resolution and interpolated-head folding read the subject.
- Server unit tests that inspect published (wire) diagnostics use a test-local reader, since the wire form has no subject.
- `docs/design/contracts/cross-file-diagnostics.md` records that consumers read the subject, never the message.

## Validation

- [x] Red first through the LSP: `an_opted_in_project_tier_keeps_w123_for_a_name_with_an_apostrophe` fails on the `rust` baseline (d7c1f7b7) with `left: [2] right: [0, 2]` on push.
- [x] Fresh settled probe (`tcl_probe.py lsp --require-fresh --settle --also-open lib.tcl diagnostics main.tcl`, project `crossFileResolution = true`): W123 at 0-based line 0 (`it's`) and line 2 (`neverDefinedAnywhereAtAll`), none for `{it's ok}` on line 1.
- [x] Oracle: Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0 all reject `it's` and `neverDefinedAnywhereAtAll` and run `{it's ok}`.
- [x] `cargo test -p tcl-compiler` (10521 passed), `-p tcl-lsp-core` (3716), `-p tcl-lsp-db` (148), `-p tcl-lsp-server` (2471), one at a time
- [x] `make rust-check` and `make prep-pr`

## Compiler / diagnostics checklist (when touching compiler behaviour, diagnostics, or analysis contracts)

- [x] Did this change alter a compiler fact contract? Yes: a W123 diagnostic now carries its subject.
- [x] I updated `docs/design/contracts/cross-file-diagnostics.md`.
- [x] No diagnostic or optimisation codes were added or changed (W123 text is unchanged).
- [x] No new design doc.

🤖 Generated with [Claude Code](https://claude.com/claude-code)

https://claude.ai/code/session_017u5g3HVCSLSGSK2VhNX9ug
