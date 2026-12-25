# #3315: TclVM miscompile: `append`, `lappend`, `lset` and `dict set` run brackets and keep backslashes in literal words
proc p {} {set d {}; dict append d k "\n"; puts [string length $d]}
p
