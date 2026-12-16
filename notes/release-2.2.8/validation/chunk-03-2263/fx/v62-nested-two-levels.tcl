proc p {} { set x 1; puts [list [list [unset x]]]; puts [catch {set x}] }
p
