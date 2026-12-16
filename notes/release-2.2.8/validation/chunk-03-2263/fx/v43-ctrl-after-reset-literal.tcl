proc p {} { set x 1; unset x; set x 2; puts $x }
p
