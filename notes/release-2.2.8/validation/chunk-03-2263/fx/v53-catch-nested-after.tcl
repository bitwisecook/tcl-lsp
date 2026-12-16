proc p {} { set x 1; catch {puts [unset x]}; puts [catch {set y $x} m]; puts $m }
p
