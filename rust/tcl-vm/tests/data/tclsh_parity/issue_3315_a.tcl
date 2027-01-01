# #3315: TclVM miscompile: `append`, `lappend`, `lset` and `dict set` run brackets and keep backslashes in literal words
proc x {} {return RAN}
proc p {} {append s {[x]}; puts $s}
p
