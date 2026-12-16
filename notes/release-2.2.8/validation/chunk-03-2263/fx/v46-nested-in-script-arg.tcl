proc p {} { set x 1; eval {puts [unset x]}; puts $x }
p
