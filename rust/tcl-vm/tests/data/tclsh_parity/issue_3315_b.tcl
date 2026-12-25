# #3315: TclVM miscompile: `append`, `lappend`, `lset` and `dict set` run brackets and keep backslashes in literal words
proc p {} {append s "\n"; puts [string length $s]}
p
