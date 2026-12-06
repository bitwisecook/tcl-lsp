# #2177 runtime verification

The runner uses the frozen p22/tclvm-before and pinned tclsh 8.4.20, 8.5.19, 8.6.18, 9.0.4 and 9.1.0, with LANG and LC_ALL set to C.UTF-8. The literal UTF-8 reporter script ran first. results.jsonl includes exit, stdout and stderr. The supplemental materialisation fixture records encoded output as hex.

| Release | Exact first/length C vs VM | regexp index pair C vs VM | Partial replace result length C vs VM |
| --- | --- | --- | --- |
| 8.4, 8.5 | 6 5 / 6 2 | 5 5 / 2 2 | 6 / 3 |
| 8.6 | 4 3 / 4 2 | 3 3 / 2 2 | 4 / 3 |
| 9.0, 9.1 | 3 2 / 3 2 | 2 2 / 2 2 | 3 / 3 |

The exact range length is 2 in all ten runs. Index slices have the expected raw-byte or UTF-16 values, including isolated surrogates. For the 8.4/8.5 range guard, pinned Tcl equates the whole range to its original and the complete supplementary slice to the original character. Frozen VM says unequal despite producing the same encoded materialisation hex. The shared compare owner compares Unicode codepoints, so this is separate evidence of representation-sensitive equality. The tested range addressing and emitted bytes match.

Regex no-match, BMP offsets, unparticipating capture sentinel and ordinary ASCII capture text agree. Non-BMP captures, match variables, all-match iteration and start offsets disagree in the three 8.x profiles. A dot and empty-pattern all scan have 6 / 4 / 3 positions by pinned release family. The frozen VM has 3 on each. A literal supplementary regexp consumes 4 / 2 / 1 subject units and the same character inside a bracket class matches those 4 / 2 / 1 units one at a time in C. Both controls reject a mere final numeric offset conversion. Text capture guards also require preserving byte and surrogate units.

The existing shared owner is tcl-cmd-core::regex::regexp_run, used by native, WASM and value analysis, with tcl-regex::AreEngine for actual matching. Use the existing TclText indexing unit projection for the subject before resolving -start, running matches and performing -all advancement. Add a model-qualified engine compilation entry for pattern literals and classes using the same units, retaining the existing ARE parser. Pattern cache already stores model/byte axes. Runtime wrapper must retain TclText's byte encoding instead of projecting subject/pattern through Value::to_str, which loses isolated surrogate input. Materialise text matches through TclText/new_text from the unit ranges, and preserve the non-match sentinel and inclusive-end conversion in indices. Keep regexp scope independent of regsub, switch, lsearch, and boolean bytecode callers unless their own controls justify changing them.

The string replace mismatch occurs both with literal and dynamic indices. The native generic and STR_REPLACE handlers independently build char vectors, as does WASM generic and compiled handling. The shared core already has string::replace but it too operates on Unicode scalars. Put model-aware indexed replacement splicing there (or in a small shared helper adjacent to range_units), preserving each wrapper's index grammar and no-op/full-replacement value identity behavior and byte-array rules. Guard supplementary/byte units, isolated surrogates and ASCII. The literal optimizer folder is ASCII-restricted. No source was edited and no Cargo command ran.
