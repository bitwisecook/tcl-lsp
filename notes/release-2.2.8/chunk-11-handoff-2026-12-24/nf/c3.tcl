proc w {} {upvar 1 n x; incr x}
proc p {} {set n 41; puts [catch {w} r]; puts $n}
p
