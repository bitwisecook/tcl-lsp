proc p {} {set i 1; set arr($i) 1; set i 2; return $i}
proc q {} {set i 1; incr arr($i); set i 2; return $i}
