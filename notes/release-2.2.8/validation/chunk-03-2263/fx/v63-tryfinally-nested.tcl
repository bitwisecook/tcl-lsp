proc p {} { set x 1; try { set r 0 } finally { puts [unset x] }; puts [catch {set x}] }
p
