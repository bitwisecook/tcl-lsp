proc p {} {set x 1; puts [string length [unset x]]; puts $x}
p
