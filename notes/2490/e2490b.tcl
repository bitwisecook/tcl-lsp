proc c1 {x} {list [foo]}
proc c2 {x} {list $x [expr {$x+1}]}
proc c3 {x} {list [expr {$x+1}]}
proc c4 {x} {lindex $x [foo]}
proc c5 {x} {lindex $x 0}
proc c6 {x} {list [expr {1/0}]; return}
proc c7 {x} {puts [expr {1/0}]; return}
proc c8 {x} {set y [expr {1/0}]}
