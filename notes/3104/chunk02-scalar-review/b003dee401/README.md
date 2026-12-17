# Fresh candidate replay at b003dee401

The focused product regression suite passed all six tests.
Fresh CLI and settled LSP agree on 305 fixture and profile pairs
on Tcl 8.4–9.1. All 100 archived #3066 rows match exactly. The 135
reported and 10 whole-array controls also agree exactly with the previously
gated 5b9745b6d9. For the 60 scalar controls, the 20 literal scalar array
reads report at the operand and the 40 element or collision controls are
quiet. No CLI W210 is suppressed in the scalar controls.
