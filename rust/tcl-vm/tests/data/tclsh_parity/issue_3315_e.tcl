# #3315: TclVM miscompile: `append`, `lappend`, `lset` and `dict set` run brackets and keep backslashes in literal words
proc x {} {return RAN}
proc p {} {set s {1 2}; lset s 0 {[x]}; puts $s}
p
