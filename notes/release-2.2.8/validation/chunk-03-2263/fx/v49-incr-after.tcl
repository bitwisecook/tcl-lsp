proc p {} { set x 1; puts [unset x]; incr x; puts $x }
p
