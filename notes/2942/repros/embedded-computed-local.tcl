proc p {dst} {set _ [upvar 1 x $dst]; set $dst 2}
proc c {} {set x 1; p local; return $x}
puts [c]
