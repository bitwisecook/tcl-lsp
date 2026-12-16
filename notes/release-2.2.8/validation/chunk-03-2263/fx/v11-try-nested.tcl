proc p {} { set x 1; try { puts [unset x] } on error m { puts $m }; puts $x }
p
