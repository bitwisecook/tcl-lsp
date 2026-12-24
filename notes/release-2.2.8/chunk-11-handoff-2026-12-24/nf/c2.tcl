proc w {} {upvar 1 n x; incr x}
proc p {} {set n 41; puts [eval {w}]; puts $n}
p
