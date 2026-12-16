proc p {c} { set x [expr {$c*2}]; if {$c} { set i 0; while {[incr x] < 5} { incr i }; puts "x=$x i=$i" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
