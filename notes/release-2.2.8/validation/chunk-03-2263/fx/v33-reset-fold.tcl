proc p {} { set x 1; puts [unset x]; set x 2; puts [expr {$x + 1}] }
p
