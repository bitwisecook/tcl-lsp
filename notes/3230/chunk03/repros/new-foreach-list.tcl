rename incr plus
proc p {} {set n 41; foreach i [list [plus n] 2] {puts $i}; puts $n}
p
