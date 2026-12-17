# min 8.5
proc p {y} {set r 0; switch -regexp -indexvar iv -- $y {^a(b) - ^c {set r $iv} default {lappend r d}}; puts $r}
p ab
p c
p z
