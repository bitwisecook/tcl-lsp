proc p {} {set n 41; set f {{} {upvar 1 n x; incr x}}; puts [apply $f]; puts $n}
p
