# #2243 — memoised compiler checks repeat T100

Owner: group 10 agent (session_017u5g3Jg3KYPEPDptkwNyZs).

## Cause

The lsp-db check memo (`CheckSolve`) re-read taints through `proc_taint_solve` with symbols interned by another
unit, so a memo hit could pair a check with the wrong unit's taint facts and report T100 twice (and, beside a
tainted `argv`, on `argc`).

## Change (branch `claude/group10-2243`, commit 1e5ed10b on rust 0f9271d8)

`compiler_checks.rs`: `push_taint_checks` / `push_module_checks` read taints with their own unit (IRULE3103 only
under the iRules dialect), output sorted by `sort_diagnostics`; lsp-db `CheckSolve { checks, optimisations }`.
Tests `compiler_check_memo_reads_taints_with_their_own_unit` (lsp-db) and e2e
`startup_argc_stays_clean_beside_tainted_argv_words`.

## Pending

Red-first through the LSP, suites tcl-compiler, tcl-lsp-db, tcl-lsp-server, gates, PR; then re-check #2577 with
this binary.
