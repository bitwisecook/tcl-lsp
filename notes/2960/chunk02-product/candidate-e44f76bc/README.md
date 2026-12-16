# Exact C10 replay at e44f76bc

Pinned Tcl matched all ten original a0/a3 executions. The fresh CLI and settled LSP match all ten diagnostic pairs. Only a3 warns at the original read, CLI 18:12 and zero-based LSP 17:11. There are zero suppressed W210 rows. Both local gates passed, including all 30 Rust smoke tests. [Product matrix](results.tsv) · [Native matrix](native-results.tsv)

The duplicate-formal native witness also prints the two variables' existence before returning, confirming that Tcl sets only `first`. The Tcl 8.6 product emits W210 for the extra nested `info exists second` query at the enclosing `puts` command. This reports the variable name operand as a value read. It is a scoped C220/C198 W210 role observation for #2954. The [minimal duplicate-formal inputs](minimal-fixtures) preserve the actual return reads without the query instrumentation. [Raw diagnostic](extra-nested-existence-query.json)

Fresh CLI and settled LSP agree for the two minimal return-read controls across all five profiles. The first target remains clear. The second target has one W210 at the return read. [Exact product probes](minimal-probes) · [Replay driver](replay-minimal.py)
