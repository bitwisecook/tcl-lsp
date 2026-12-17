# min 8.5
proc p {y} {set r 0; switch -regexp -matchvar m -indexvar iv -- $y {^(a)b - ^c {set r [list $m $iv]} default {incr r}}; puts $r}
p ab
p c
p z
