proc d1 {x} {list $x}
proc d2 {x} {set y [list $x]}
proc d3 {x} {lindex $x 0}
proc d4 {x} {set y [lindex $x 0]}
proc d5 {x} {llength $x}
proc d6 {x} {list $x; return}
