proc p {} {set x 1; puts [expr {0 && [unset x]}]; puts $x}
p
