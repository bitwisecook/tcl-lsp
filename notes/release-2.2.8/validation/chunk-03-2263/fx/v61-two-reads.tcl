proc p {} { set x 1; puts [unset x]; puts [info exists x]; puts [catch {set x}]; set x 9; puts $x }
p
