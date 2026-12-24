proc w {} {upvar 2 n x; incr x}
proc p {} {set n 41; puts [apply {{} {w}}]; puts $n}
p
