# Fresh Tcltest product replay after the last review fixes

CLI and settled LSP were built from `19a036f8f0927497c1f0491e3fb0297e3c7d77ba`.
The original screenshots stay clear and both early-read controls warn
at the actual variable read. All 100 profile and fixture combinations
match the archived source positions in CLI and settled LSP. No W210 was
suppressed. All eight focused compiler controls passed separately.

The replay used the exact binary bytes and mtimes in a clean tracked
source checkout. The probe ran with `--require-fresh`. The next PR head
`9a2b827` merges disjoint runtime and VM cancellation changes from
`rust` and is under exact-head CI and review.

[Results](results.tsv) · [Source comparison](comparison.log) ·
[Freshness](provenance.log) · [Binary hashes](binary-hashes.txt) ·
[Focused compiler controls](compiler-controls.log) ·
[Final settled LSP control](../../control-review/loop-and-concat-lsp-green.json)
