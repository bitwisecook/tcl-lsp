# min 8.5
proc p {y} {set r 0; switch -regexp -nocase -- $y {^a - ^b {set r AB} default {lappend r d}}; puts $r}
p A1
p B1
p ZZ
