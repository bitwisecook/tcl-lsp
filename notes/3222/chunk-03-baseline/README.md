# Independent O100 baseline for #3222

A fresh debug CLI built from rust `fcdd6e7e4d80b32c6e5aba38ec47f59e747242c2` reproduces the variable-amount overflow under Tcl 9.0.5 and 9.1.0. Both native interpreters print `value=9223372036854775808` for the original script. The optimiser substitutes the increment amount, and the rewritten script prints `value=-9223372036854775808`.

The direct execution and execution through `source` match in 36 of 40 comparisons using the generic or matching-release optimiser profile. The broader cross-release matrix matches in 108 of 120 rows. All mismatches concern the variable-amount overflow fixture executed on the two Tcl 9 pins. Ordinary increments and literal-amount overflow controls match throughout. The runner compares exit status, stdout, stderr, and the result and completion code from `source` on all five pins (8.4.20, 8.5.19, 8.6.18, 9.0.5, and 9.1.0).

The CLI diagnostic probe used `--require-fresh --show-suppressed` with all five dialects. Its output is in `fresh.json`. `baseline.jsonl` contains every comparison. The replay runner is adapted from the C231 audit receipt.
