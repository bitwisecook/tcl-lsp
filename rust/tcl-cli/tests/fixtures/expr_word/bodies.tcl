proc b01 {x} {puts [expr {1+$x}]}
proc b03 {} {puts [expr {1/0}]}
proc b04 {x} {lappend q [expr {$x*2}]}
proc b05 {x} {foo $x [expr {$x-1}]}
proc b07 {x} {set y [expr {$x+1}]}
proc b08 {x} {puts [expr {$x}] [expr {$x+1}]}
proc b11 {} {set y [expr {1/0}]}
