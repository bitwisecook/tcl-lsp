proc rd {n} {upvar 1 $n v; return $v}
proc c {} {return [rd ::g]}
set g 1
puts [c]
puts $g
