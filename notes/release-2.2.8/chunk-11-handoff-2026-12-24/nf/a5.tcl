proc p {} {set n 41; puts [uplevel #1 {incr n}]; puts $n}
p
