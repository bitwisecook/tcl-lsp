proc p {} {set i 0; set a([string length [incr i]]) 5; return $i}
puts [p]
