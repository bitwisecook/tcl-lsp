proc p {} { set x 1; set i 0; while {$i < 2} { if {$i == 1} { puts [unset x] }; incr i }; puts [catch {set x} m]; puts $m }
p
