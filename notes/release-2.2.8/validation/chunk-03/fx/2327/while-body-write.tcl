proc p {c} { set x [expr {$c*2}]; if {$c} { set i 0; while {$i < 1} { incr i; set x 99 }; puts "x=$x" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
