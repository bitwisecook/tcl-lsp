rename incr plus
proc p {} {set n 41; set r [expr {[plus n] + 1}]; puts $r; puts $n}
p
