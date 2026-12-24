proc plus {v} {upvar 1 $v x; incr x}
proc p {} {set n 41; puts [plus n]; puts $n}
p
