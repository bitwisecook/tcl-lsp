# min 8.5
proc p {y} {set r 0; switch -regexp -matchvar m -- $y {^(a)(b) - ^(c) {set r $m} default {lappend r d}}; puts $r}
p ab
p c
p z
