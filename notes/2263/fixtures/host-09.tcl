proc p {} {set x 1; puts [unset x] $x}
p
