# #2933 shared numeric reads

The two first regressions failed against the existing code. `tcl_8_4_double_classification_uses_the_c_reader` gets `(false, 1)` for `09`, where Tcl 8.4.20 gets `(true, -1)`. `string_is_double_folds_under_the_selected_release` fails on Tcl 8.5 because optimisation changes `0\n0\n` to `1\n0\n`. The existing [C212 engine fixtures](../release-2.2.8/engine-reference/c212/README.md) and the [C228 rewrite recheck](../release-2.2.8/c228/README.md) record the surrounding controls.

The candidate shares `NumberRead` between the string classifiers, the registry fold and the index reader. Tcl 8.4's double classifier uses its complete unsigned-integer read followed by the C floating-point prefix rules. The other profiles use their existing `TclParseNumber` grammar. The standalone numeric reader matched 877 spellings and fail indices on each of the five pinned shells. The controls cover octal ambiguity, hexadecimal overflow and subnormals, NaN payloads, partial reads and leading and trailing space. Both shipped engines, the optimiser and the full crate suites still need to be rechecked from this issue worktree.

The fresh baseline CLI and settled language server agree on all 40 diagnostic comparisons for the eight C212 and C228 fixtures under the five selected profiles. A standalone harness compiling the candidate number, index and string-class modules passed 67 unit tests, including the Tcl 8.4 double regression.

A VM runner linked from the #2941 build also reproduced C212 through the Tcl 8.4 compiled-command path. It prints `09 0` and `0x1p3 0` where the reference prints `09 1` and `0x1p3 1`. The #2941 build carries the same numeric reader as `c66259ff8`.

## Remaining numeric controls

The [C146 exact and sorted search cases](repros/c146-real-search.tcl) fail on the baseline at a hexadecimal pattern and return indices 1, 1, 1, 1 in all five native releases. The sort control already returns the expected order. The candidate shares the typed real-key read between sorting and searching, and reads a search pattern once. A standalone core probe using the VM's value adapter matched both pattern and key cases under each release. Full binaries and suites are pending.

The exploratory file-entry runner matched all 15 C168 classifier comparisons. The C167 increment matrix matched four releases and differed in 39 Tcl 8.6 rows, all in the integer error code already tracked as C158. The wider sweep remains open. The [additional controls](repros/number-scope-controls.tcl) reproduce C34, C146, C156 and C157. They also confirm the standalone 8.4 shift, addition and minimum-value display gaps. The C143 subnormal read agreed in this exploratory comparison. Recheck each result with fresh binaries from the issue worktree before changing its completion status.

The [C156 float-packing boundary control](repros/c156-float-pack.tcl) is also relevant to [#2999](https://github.com/bitwisecook/tcl-lsp/issues/2999). All five native Tcl releases pack the exact overflow midpoint as the finite maximum (ffff7f7f in the native little-endian format). Tcl 8.4–8.6 also clamp values above it and large negative values. Tcl 9.0 and 9.1 pack larger magnitudes as signed infinity. Both exploratory engines pack infinity at the midpoint. The control compares the maximum, midpoint, one binary64 step above it, and large values of each sign.
