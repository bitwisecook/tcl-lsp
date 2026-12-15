proc p {} {set _ [upvar 1 x local]; set local 2}
proc c {} {set x 1; p; return $x}
puts [c]
