proc p {} {set v 1; uplevel 0 {incr v}; puts $v; eval {set v 7}; puts $v; eval set v 8; puts $v; eval [list set v 9]; puts $v}
p
