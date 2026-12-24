proc p {} {set n 41; puts [apply {{} {upvar 1 n x; incr x}}]; puts $n}
p
