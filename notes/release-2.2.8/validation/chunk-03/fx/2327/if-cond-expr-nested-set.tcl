proc p {c} { set x [expr {$c*2}]; if {$c || [expr {[set x 41] > 0}]} { puts "x=$x" } else { puts "e x=$x" } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
