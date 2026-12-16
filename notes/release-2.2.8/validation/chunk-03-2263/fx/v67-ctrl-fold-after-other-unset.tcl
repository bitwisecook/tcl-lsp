proc p {} { set x 7; set y 1; puts [unset y]; puts [expr {$x * 2}] }
p
