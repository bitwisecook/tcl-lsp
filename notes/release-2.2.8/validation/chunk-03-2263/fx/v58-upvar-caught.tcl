proc q {n} { upvar 1 $n v; puts [unset v] }
proc p {} { set x 1; q x; puts [catch {set x} m]; puts $m }
p
