proc p {} { set x 1; for {set i 0; set j [unset x]} {$i < 1} {incr i} { }; puts $x }
p
