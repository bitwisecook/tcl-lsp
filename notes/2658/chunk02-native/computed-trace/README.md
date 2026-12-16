# Computed execution-trace subcommands

These four controls use the same-frame alias write followed by a read of the target. An execution trace resolves the computed subcommand to `add` and clears the target on exit from `set`. Plain and nested invocations go through both the original command and an interpreter alias. The old W210 proof reported no warning.

All four controls fail at the read on each pinned Tcl release. Run each Tcl script as a file with the five pinned interpreters. Expect exit 1 and the first error in the result table. [20 native results](native.tsv)
