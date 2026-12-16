# Ordered W210 reads after the independent review

The three eager-script witnesses fail while reading `x` in all five
pinned Tcl interpreters. In the first two, earlier substitutions
replace a command before its next use. In the third, an escaped
script writes `unlike`. The guarded loop succeeds. Its negated and
unset controls both fail while reading `x`. The native replay
matched all 30 cases under Tcl 8.4.20, 8.5.19, 8.6.18, 9.0.5 and 9.1.0.

Both new CLI tests failed at regression-only `c9ffb121`, where the
candidate suppressed all three eager reads and warned inside the
guarded loop. C213 now keeps the CFG verdict when dispatch becomes
uncertain or an in-frame script has no precise source mapping.
C198 applies the loop predicate's true edge when entering the loop
body. An unset in that body still invalidates the binding.

All seven #2954 focused tests passed at `61b16a98` after the repair
`c2c23609` and the upstream #3058 merge. Both original before-write
and other-frame controls remain in the suite.

[Native verdicts](results.tsv) · [Native transcripts](transcripts.json) ·
[Before](regression-before.log) · [After](regression-after.log)

A fresh CLI replay at `61b16a98` matched the native verdict in all
30 fixture and profile combinations, with zero suppressed warnings.
The two guarded and mutated frame controls still distinguish the
actual evaluation order. [Five-profile CLI results](product/results.tsv)

The complete C213 CLI matrix was rerun on the same revision. All 85
verdicts and expected source anchors match, with zero suppressed W210.
The batched probes validate the original fixture hashes and require
fresh product binaries. [C213 matrix](c213/results.tsv)
