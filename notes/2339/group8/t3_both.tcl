proc p {} {set i 0; set j 0; set a([incr i]) [incr j]; return $i/$j}
puts [p]
