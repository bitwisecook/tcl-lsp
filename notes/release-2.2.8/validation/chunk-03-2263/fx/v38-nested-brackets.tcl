proc p {} { set x 1; puts [string length [string cat [unset x] q]]; puts $x }
p
