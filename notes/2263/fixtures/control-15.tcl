proc p {} {set x 1; puts [catch {error stop; unset x}]; puts $x}
p
