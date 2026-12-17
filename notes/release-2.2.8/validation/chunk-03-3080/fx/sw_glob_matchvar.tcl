# min 8.5
proc p {y} {set r 0; switch -glob -matchvar m -- $y {a* - b* {set r $m} default {lappend r d}}; puts $r}
p a1
p z
