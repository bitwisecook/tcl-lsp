proc bump {nm} {eval [list upvar 1 $nm v]; incr v}
proc p {} {set x 9; if {[bump x]>3} {puts $x}}
p
