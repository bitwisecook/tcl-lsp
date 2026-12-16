proc p {} { set x 1; uplevel 0 {puts [unset x]}; puts $x }
p
