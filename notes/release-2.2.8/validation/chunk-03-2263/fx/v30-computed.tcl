proc p {} { set x 1; set n x; puts [unset $n]; puts $x }
p
