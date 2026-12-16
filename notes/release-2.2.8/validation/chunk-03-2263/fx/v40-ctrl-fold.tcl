proc p {} { set x 1; set y 2; puts [unset y]; puts $x }
p
