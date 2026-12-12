# External reports to re-check on the 2.2.8 RC

GitHub listed 28 issues by external reporters closed since the v2.2.5 publication date. The 25 cases from the [v2.2.7 evidence](../release-2.2.7/external-recheck-3dfc1c2627.json) are #2181, #2242, #2265, #2286–#2289, #2497–#2507, #2532, #2555, #2573–#2576 and #2728. Reuse their original witnesses and controls on fresh RC binaries. For #2286, #2287 and #2289, use the full upstream sources identified in the [v2.2.7 notes](../release-2.2.7/README.md) as well.

- #2166 closed before v2.2.6. Re-check explicit Jim selection, shebang detection, and LSP language ID on the RC. The tracker links the fix to #2304. [#2166](https://github.com/bitwisecook/tcl-lsp/issues/2166)
- #2117 closed with #2917. Re-run both screenshot spellings, the missing-variable case and both early-read controls. The latest control gap and evidence are in the [tcltest baseline](tcltest-baseline/README.md). [#2117](https://github.com/bitwisecook/tcl-lsp/issues/2117)
- #2733 remains open for four completion contexts. Its original iRules cases and the completed follow-up controls shipped in 2.2.7. Re-check those on the RC too, including both screenshot positions. [2.2.7 issue verification](https://github.com/bitwisecook/tcl-lsp/issues/2733#issuecomment-7621885015)
- #2021 was closed after the reporter had not reproduced the orphaned 2.2.3 server on 2.2.4. The maintainer's closing comment identifies no fix in the v2.2.5-to-RC range, so this case is outside the fixed-report re-check. [#2021 closing comment](https://github.com/bitwisecook/tcl-lsp/issues/2021#issuecomment-7458584486)

Refresh the list before the RC, including any newly fixed external reports and any issues opened after this inventory. The catalogued receipts are pre-RC evidence.
