# #2243 — memoised compiler checks repeat T100

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Cause

The lsp-db check memo (`CheckSolve`) re-read taints through `proc_taint_solve` with symbols interned by another
unit, so a memo hit could pair a check with the wrong unit's taint facts and report T100 twice (and, beside a
tainted `argv`, on `argc`).

## Change (branch `claude/group10-2243`, commit 1c7051f5 on rust a44291bb; first committed as 1e5ed10b on 0f9271d8)

`compiler_checks.rs`: `push_taint_checks` / `push_module_checks` read taints with their own unit (IRULE3103 only
under the iRules dialect), output sorted by `sort_diagnostics`; lsp-db `CheckSolve { checks, optimisations }`.
Tests `compiler_check_memo_reads_taints_with_their_own_unit` (lsp-db) and e2e
`startup_argc_stays_clean_beside_tainted_argv_words`.

## Red first and green (`red.log`, `green.log`)

`run2243.sh` swaps in rust's `compilation_unit.rs`, `compiler_checks.rs` and lsp-db `lib.rs` (tests kept), then:

- red: `cargo test -p tcl-lsp-db --test compiler_check_corpus compiler_check_memo_reads_taints_with_their_own_unit`
  FAILED (corpus line 362, T100 in the memoised checks); `cargo test -p tcl-lsp-server --test e2e
  startup_argc_stays_clean_beside_tainted_argv_words` FAILED (diagnostics.rs 2067). Fresh `tcl-lsp-server`
  (00:27:21Z) settled on tcllib 2.0 `modules/imap4/imap4.tcl`: T100 at 1-based 1331:8 and 1332:23 in 6 of 6 runs.
  Fresh `tcl diag` on the same file: no T100 (the uncached path), as the issue says.
- green (restored, server 00:31:19Z): both tests pass; settled LSP on imap4.tcl: 0 T100 in 6 of 6 runs; CLI
  unchanged (no T100; 36 diagnostics, 3 suppressed, the same as red).

## Gates and PR

- On 1c7051f5: `cargo test -p tcl-compiler` 10525 passed (6m36s), `-p tcl-lsp-db` 149 (3m13s), `-p tcl-lsp-server`
  2478 (10m09s), one at a time. `make rust-check` failed on clippy `too_many_lines` (`proc_taint_solve` 104/100).
- Amended (unpushed) to 180596cc: the memoised taint solve moves into `solve_taints` beside
  `solve_optimisations` (pure move). `-p tcl-lsp-db` 149 passed, `-p tcl-lsp-server` 2478 passed, `make rust-check`
  passed (7m38s), `make prep-pr` passed (3m33s), clean tree.
- tclsh 8.4–9.1: `argc` is 3, a strict integer, for three words (`argc-oracle.log`).
- Pushed `claude/group10-2243` at 180596cc (base rust a44291bb); PR #2847 into rust.

2026-12-09 03:1x: #2821 (serde off the yanked 1.0.229) merged into rust at 03:08Z; merged rust c15ee09e into the PR branch (no rebase), PR #2847 head 2bbad273.
