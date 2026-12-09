proc p {} {set i 0; set a([incr i]) [expr {1+1}]; return $i}
puts [p]
