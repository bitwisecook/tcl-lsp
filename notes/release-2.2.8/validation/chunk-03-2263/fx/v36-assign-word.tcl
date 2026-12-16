proc p {} { set x 1; set y [string cat [unset x] z]; puts $y; puts $x }
p
