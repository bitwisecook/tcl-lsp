# Ordered by-name positions and strict unbind completion

The regression-only revision `b08b01a9` fails both compiler assertions. In `dict with with {}`, W210 starts at byte 38 on the subcommand. The variable operand starts at byte 43. In the other witness, the strict unbind raises before the subsequent dollar read, which still reports W210 on the regression-only revision. [Fail-first compiler tests](fail-first-b08b01a9.log)

All five pinned Tcl shells distinguish the strict and quiet forms. Strict `unset` fails at the unbind and `unset -nocomplain` reaches the missing value read. The duplicate-spelling fixture raises for variable `with` on all four releases with dictionaries. Tcl 8.4.20 reports the expected unavailable command. [Native status table](native.tsv)

At `0010b0f9` the ordered read walk prefers source positions from exact variable roles. It passes proven existence facts to the existing registry's unbind evaluator. On error, it preserves the completed unbind prefix and removes the normal continuation. The strict path stays clear, while the quiet path reports the genuine reachable read. All 21 focused compiler checks pass. [Passing controls](passing-0010b0f9.log)
