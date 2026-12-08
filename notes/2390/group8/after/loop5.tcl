proc ::f {} { set x 0; foreach v {1 2} { set x $v }; return [expr {$x + 1}] }
puts [::f]
