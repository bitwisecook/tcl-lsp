proc p {} { set x 1; puts [unset x]; puts [catch {set x} m]; puts $m; puts [catch {puts $x} m]; puts $m }
p
