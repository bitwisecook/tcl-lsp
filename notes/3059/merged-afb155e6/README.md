# #3059 C248: merged replay on `rust` `afb155e6`

Chunk 14, 2026-12-17. PR #3129 (`claude/2.2.8-14-3059`, head `294aad80`) merged at `afb155e64cf6b66ad736696fc548c4a6c172819a`. This replay used a clean build of the merge (`cargo clean`, then debug `tcl` and `tcl-lsp-server`). The scratch root is shown as `<R>` in the copies here. Output: [replay.txt](replay.txt), [pos.md](pos.md), [nopos.md](nopos.md).

- The issue's repro with a position (`main.tcl:2:7`): the outside path appears only in the two verbatim copies of `main.tcl`. There are 0 `file://` URIs (4 before). The definition and references URIs, in both the Markdown and the bundle outputs, are `[external]/9086b128…/out.tcl`, under the same fingerprint as the `tclIndex` label.
- Without a position: unchanged (2 verbatim copies, 0 `file://`).
- `tcl report --replay`: no differences for both reports.
- The LSP "Generate Issue Report" path: `cargo test -p tcl-lsp-server --test e2e issue_report` 6 passed, including `the_editor_report_keeps_no_outside_definition_path`. The C86 controls: `--lib issue_report` 20 passed and `tcl-cli --test report` 16 passed.

Fix: `rust/tcl-lsp-server/src/issue_report/redact.rs` fingerprints any `file://` URI left after the root and home rules, with the external index label's directory key. Contract: `docs/design/contracts/issue-report.md` § Redaction item 2. Gates: `make rust-check` and `make prep-pr` passed on `2d10c061`. CI was green on `294aad80` after one re-run of two VS Code timeout jobs, which `rust` passes. The exact-head Codex review was clean.

Left out of this fix: the issue's relative `../outside/lib` replay exit 1. It is a replay-root limitation, not a leak.

Issue verification: https://github.com/bitwisecook/tcl-lsp/issues/3059#issuecomment-7823975601
