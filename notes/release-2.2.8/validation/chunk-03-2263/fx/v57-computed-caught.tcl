proc p {} { set x 1; set n x; puts [unset $n]; puts [catch {set x} m]; puts $m }
p
