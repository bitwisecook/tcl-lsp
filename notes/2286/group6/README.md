# #2286, group 6: W210 on a tcltest `-body` read of a `-setup` variable, LSP only

Cases (1-based positions): `t9` the report's `MpfitClassTest-9` reduced; `m0` the same shape (`catch {set optimizer [Mpfit new
-pdata $pdata]} errorStr` in `-body`, `pdata` set in `-setup`); `m1` reads `$missing` instead; `q0` `m0` with qualified
`tcltest::test` and no import; `v8` the existing unit test's `shared-1`. `oracle.tcl` stubs `Mpfit`, enables the
constraints and runs the case under tcltest; `oracle.txt`: 8.5.19, 8.6.18, 9.0.5, 9.1.0 return `obj` for `m0`, `q0`, `t9`
(the body read the setup's variable) and `can't read "missing"` for `m1`; 8.4.20 fails the setup (no `dict`).

| case | base CLI | base settled LSP (0-based) |
|---|---|---|
| t9 | – | W210 `pdata` 2:0 |
| m0 | – | W210 `pdata` 2:0 |
| m1 | W210 `missing` 3:1 | W210 |
| q0 | – | – |
| v8 | – | W210 `prepared` 2:8 |

Owner: the CLI runs `Analyser::analyse`, the server's push path `analyse_per_item`. The read sits in a `Statement::Barrier`
(the `test` call whose scripts the CFG keeps opaque); `record_chain_w210_uses` exempts it when `barrier_body_locally_sets`
finds the write in a body of the barrier, resolving the head through `Analyser::head_identities`. `analyse` fills
`head_identities` in `prepare_document_commands`; `per_item_setup` never did (it built a local realm only for iRules event
bodies), so the bare imported `test` stayed `test`, no body role resolved, and the setup's write was invisible. Measured with a
throwaway example over `v6`/`v8`: `analyse` no W210, `analyse_per_item` W210, same `all_variables` and `namespace_imports`.

Fix (branch `claude/group6-2286`, base rust 6ece234d): `per_item_setup` sets `head_identities` from the top-level segmentation,
as `analyse` does, and the iRules event-body scan reads it. Tests: `per_item::tests::top_level_import_resolves_the_shell_heads`
(`eq`: per-item result equals `analyse`), `tcltest_setup_body_and_cleanup_share_variables_2286` (both walks, five dialects,
`shared-1`, the `catch` shape, the `missing` control), and e2e `imported_tcltest_body_reads_its_setup_end_to_end`.

Red, then green (commit cae768c3; red reverts only the `per_item_setup` hunk, tests kept; `red-green.txt`, `red-detail.txt`):

    cargo test -p tcl-compiler --lib -- top_level_import_resolves_the_shell_heads tcltest_setup_body_and_cleanup_share_variables_2286   red FAILED (2); green ok
    cargo test -p tcl-lsp-server --test e2e imported_tcltest_body_reads_its_setup_end_to_end   red FAILED ({"W210"}); green ok

Green probes (`green-cli.txt`: `w210.py`, i.e. `tcl_probe.py diag --dialect tcl8.6 --dialect tcl9.0 --require-fresh
--show-suppressed --oracle`; `green-lsp.txt`: `tcl_probe.py lsp diagnostics --settle --require-fresh`, fresh server): CLI and
settled LSP agree on all five cases, W210 only on `m1` (`missing`, CLI 3:1, LSP 0-based 2:0).

Suites on cae768c3's tree: tcl-compiler 10528/0 (includes `per_item_corpus`), tcl-cli 351/0, tcl-lsp-server 2481/0.
