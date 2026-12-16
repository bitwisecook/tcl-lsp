proc p {} { set x 1; set r [expr {$x ? [unset x] : 0}]; puts $x }
p
