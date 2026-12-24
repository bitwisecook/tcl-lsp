proc w {a} {upvar 1 n x; incr x; return $a}
proc p {} {set n 0; puts [lmap a {1 2} {w $a}]; puts $n}
p
