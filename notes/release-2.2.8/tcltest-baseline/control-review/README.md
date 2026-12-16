# Native controls from the tcltest PR review

The scripts execute the body recovered by W210 and print its completion result. All 54 executions matched. Loop and switch controls run on all five pinned Tcl releases. The three `try` controls run on 8.6.18, 9.0.5 and 9.1.0, where `try` is available. An unset-variable diagnostic in the table accompanies exit 1. All other rows exit 0. [Native results](results.tsv)
