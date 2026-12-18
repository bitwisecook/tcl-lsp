proc w {} {upvar 1 n x; set x 7}
proc t {} {tailcall w}
proc q {} {set n 1; t; return $n}
puts [q]
