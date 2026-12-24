proc w {} {upvar 1 n x; incr x}
proc p {} {set n 41; puts [if 1 {w}]; puts $n}
p
