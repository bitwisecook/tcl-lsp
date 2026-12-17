proc p {y} {set r {}; switch -- $y {a - b - c {lappend r 1} d - e {set r X} default {lappend r def}}; puts $r}
p a
p c
p d
p e
p f
