# #2366 — group 13

Owner: group 13 agent (session claude/sleepy-edison-ggux2g). Product branch `claude/group13-2366` off rust 79857da2.

## Reproduction (before, rust 79857da2)

Fresh binaries built from 79857da2 (`cargo build -p tcl-cli -p tcl-lsp-server`), copied as the "before" product.

- `tcl_probe.py diag 2366.tcl --dialect tcl8.6 --dialect tcl9.0 --require-fresh --show-suppressed` → `I230` at 7:8 (1-based) in both dialects ([before-diag.txt](before-diag.txt)).
- `tcl opt --dialect {tcl8.4,tcl8.5,tcl8.6,tcl9.0,tcl9.1} --profile full 2366.tcl` → source unchanged, exit 0, no rewrites ([before-opt.txt](before-opt.txt)).
- Settled LSP (`tcl_probe.py lsp diagnostics --settle`) → `I230` at 6:7 (0-based) ([before-lsp.txt](before-lsp.txt)).
- LSP `workspace/executeCommand tcl-lsp.optimiseDocument [uri, "full"]` → `optimisations: []`, source unchanged ([before-lsp-optimise.txt](before-lsp-optimise.txt)).
- Sidecar: `sidecar/nested/tcl8.6.tcl.stubs` (`-frame own`) below `sidecar/tcl8.6.tcl.stubs` (`-frame caller`): `tcl diag` gives I230 from the nearest sidecar; `tcl opt` keeps `puts other` ([sidecar-cli-before-after.txt](sidecar-cli-before-after.txt)).

Cause: `optimise_with_dialect` built its unit with `build_for_profile` (no `declared_commands`), so every optimiser front end (`tcl opt`, MCP `optimize`, `tcl-lsp.optimiseDocument`, `tcl dis/compwasm -O`, minify aggressive) read a stubbed command as unseen, while `tcl diag`/LSP diagnostics build theirs from `document_declared_surface`.

## Regression first

`tcl-cli/tests/cli.rs::opt_reads_the_document_stub_declarations_diag_reads` failed at the exact program on the unfixed tree (`tests/cli.rs:1524`, `puts other` kept; [red-test.txt](red-test.txt)). It also covers the unstated-stub control (still widens), the nearest sidecar and inline-over-sidecar precedence (`-frame caller` inline keeps the branch).

## Fix

- `tcl_compiler::analyser::utils::declared_surface_over(source, sidecar)` — the inline block declared over an already-read sidecar; `document_declared_surface` now goes through it (one ingestion owner).
- `optimiser::manager::optimise_declaring(source, sidecar, …)` builds the unit with `declared_commands`; `optimise_with_dialect` is it with no sidecar, so every consumer reads inline stubs.
- `optimise_source_multipass_admitting` / `optimise_under_policy` take the sidecar once per document; each pass rescans only the current text's inline block (no per-pass sidecar I/O).
- `tcl opt` reads the nearest sidecar under the profile name (as `tcl diag` does); the server's `optimiseDocument` under the document's own dialect spelling (as `declared_command_surface` does); MCP has no path.

## After (fresh build of the branch)

- `tcl opt --profile full` folds on all five dialects (O112), aggressive also O126 (`set g 5` removed — sound under `-frame own`).
- LSP `optimiseDocument`: inline and sidecar both fold (`['O112']`) ([lsp-optimise-before-after.txt](lsp-optimise-before-after.txt)).
- Oracle: original vs every rewrite (full + aggressive, five releases) with `proc db_query {sql} {}` prelude: identical stdout `five`, empty stderr, result and exit 0 on 8.4.20, 8.5.19, 8.6.18, 9.0.5, 9.1.0 ([oracle-compare.txt](oracle-compare.txt)).
- New e2e: `tcl-lsp-server/tests/e2e/commands.rs::optimise_document_reads_the_documents_stub_declarations` (inline, unstated control, sidecar).
