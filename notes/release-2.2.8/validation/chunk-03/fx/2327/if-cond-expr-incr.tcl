proc p {c} { set x [expr {$c*2}]; if {[expr {[incr x] > 1}]} { puts "big x=$x" } else { puts "small x=$x" } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
