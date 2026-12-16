proc p {} { set x 1; upvar 0 x y; puts [unset y]; puts $x }
p
