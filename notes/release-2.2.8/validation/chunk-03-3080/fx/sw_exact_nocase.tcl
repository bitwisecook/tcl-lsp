# min 8.5
proc p {y} {set r 0; switch -exact -nocase -- $y {a - b {set r AB} default {lappend r d}}; puts $r}
p A
p B
p ZZ
