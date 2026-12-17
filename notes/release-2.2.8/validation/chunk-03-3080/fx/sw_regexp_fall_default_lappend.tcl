proc p {y} {set r 0; switch -regexp -- $y {^a - ^b {set r AB} ^c {set r C} default {lappend r d}}; puts $r}
p a1
p b1
p c1
p zz
