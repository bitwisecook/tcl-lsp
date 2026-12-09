proc p {} {set i 0; set a(1) 0; incr a([incr i]); return $i/$a(1)}
puts [p]
