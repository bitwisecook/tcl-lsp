proc p {} {set i 1; set a($i) $i; if {[array exists a]} {return y[array exists a]} ; return n}
puts [catch p m]$m
