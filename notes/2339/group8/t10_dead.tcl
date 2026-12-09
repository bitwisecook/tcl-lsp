proc p {} {set i 0; set a([incr i]) 5; set a(x) 1; return $i}
puts [p]
