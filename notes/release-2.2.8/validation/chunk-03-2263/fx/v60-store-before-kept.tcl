proc p {} { set x 1; set y [unset x]; set x 5; set z [expr {$x * 2}]; puts "$y $z" }
p
