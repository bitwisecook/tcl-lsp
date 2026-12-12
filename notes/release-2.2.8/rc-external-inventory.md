# External reports to re-check on the 2.2.8 RC

GitHub listed 28 issues by external reporters closed since the v2.2.5 publication date. The 25 cases from the [v2.2.7 evidence](../release-2.2.7/external-recheck-3dfc1c2627.json) are #2181, #2242, #2265, #2286–#2289, #2497–#2507, #2532, #2555, #2573–#2576 and #2728. Reuse their original witnesses and controls on fresh RC binaries. For #2286, #2287 and #2289, also use the full upstream sources identified in the [v2.2.7 notes](../release-2.2.7/README.md).

- #2286 has all four named tests in `test/test.test`. [Pinned tclopt source](https://github.com/georgtree/tclopt/blob/7d18e358184a79242093a90a895c98eb4091eaa1/test/test.test)
- #2287 uses `test/native.test`. Compare the original with one copy whose `namespace import ::tcltest::*` moves inside `namespace eval ::nativeTest`. [Pinned tclopt source](https://github.com/georgtree/tclopt/blob/7d18e358184a79242093a90a895c98eb4091eaa1/test/native.test)
- #2289's `tests/RBC.vector.load.A.test` has moved to `tests/runtime/vector/vector.load.test` at the pinned revision. The `New` helper still creates `vectorCoreChild`. [Pinned rbc-tk9 source](https://github.com/georgtree/rbc-tk9/blob/f2b9121b310cb186d8a55e04483aac8430b69e4a/tests/runtime/vector/vector.load.test)

- #2166 closed before v2.2.6. Re-check the reporter’s two-word `proc` with a statics list, explicit Jim selection, shebang detection, and LSP language ID on the RC. The tracker links the fix to #2304. [Reporter’s example](https://github.com/bitwisecook/tcl-lsp/issues/2166#issuecomment-5765255006)
- #2117 closed with #2917. Re-run both screenshot spellings, the missing-variable case and both early-read controls. The latest control gap and evidence are in the [tcltest baseline](tcltest-baseline/README.md). [#2117](https://github.com/bitwisecook/tcl-lsp/issues/2117)
- #2733 remains open for four completion contexts. Its original iRules cases and the completed follow-up controls shipped in 2.2.7. Re-check those on the RC too, including both screenshot positions. [2.2.7 issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7621885015)
- #2021 was closed after the reporter had not reproduced the orphaned 2.2.3 server on 2.2.4. The maintainer's closing comment identifies no fix in the v2.2.5-to-RC range, so this case is outside the fixed-report re-check. [#2021 closing comment](https://github.com/bitwisecook/tcl-lsp/issues/2021#issuecomment-7458584486)

Refresh the list before the RC, including any newly fixed external reports and any issues opened after this inventory. The catalogued receipts are pre-RC evidence.
