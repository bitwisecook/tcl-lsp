# #3216 on the eligible #3067 base

The current-base checkpoint is `74280f36348bd9c1426b503e1eba5c9710df1bea` on actual `1f5eb3ea69b2d73e6ed6fcabcc183b64bcf6463f`. Its other parent is the reviewed preparation `d5abf1f018b13e9c9de08ef81ea205ff1c746da5`. The tree matches the read-only merge preview `554808b3207f7fd066cc8fd3eb062d44e50654e2`. The steward accepted #3067 and cleared this turn in A00.74.

The standalone paths carry the landed #3069 `obj::Owned` reference and compiled-literal dispatch helper. Argument location construction finishes before recursive dispatch and preserves the count-based cleanup for suspended coroutines. Package registration observes the retained script name and the current release. Independent read-only review confirmed both parents' VM paths, including the inherited continuation and `lindex` error handling. The shared CLI fixture retains 49 tests and adds no duplicate names. Both parent comparisons pass `git diff --check`. [Preparation and ownership details](../prep-eb3dc1800/README.md)

`make rust-check` and `make prep-pr` passed on the exact checkpoint, including all 393 core backings and all 30 smoke tests. The verified tree was clean after both gates.

Fresh builds repeat all 244 published frame results. Of those, 238 match the native outputs byte for byte. The six C107 standalone runner stderr differences preserve stdout and exit status. All 12 direct uplevel rows match. [Broad frame replay](frames.json) · [Direct frame replay](direct-uplevel.json)

All 243 inherited comparisons pass, including 65 #3009, 77 #2958, 30 #2545, 11 C89 and 60 compiled exception comparisons. Both runtimes match the 16 built-in dict rows. TclVM matches all 16 package loader rows. The five fresh CLI profiles pass their pinned oracles and the fresh server reports zero settled diagnostics. [#3009](inherited-3009.txt) · [#2958](inherited-2958.txt) · [#2545](inherited-2545.txt) · [C89](inherited-C89.txt) · [Exception controls](inherited-compiled-controls.txt) · [Dict](dict-ensemble.json) · [Packages](package-loader.json) · [CLI](cli.json) · [LSP](lsp.json)

The standalone coroutine returns `source 1` on file entry as in the preparation checkpoint. TclVM and native Tcl return `eval 0`. All three match in stdin mode. The standalone file-entry difference remains in #3008's open C106 scope. [Coroutine comparison](coroutine-source.json)

The standalone suite without libtommath passes all 887 tests with default stack settings. [Fallback suite](fallback.txt)
