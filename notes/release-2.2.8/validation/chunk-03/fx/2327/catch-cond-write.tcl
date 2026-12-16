proc p {c} { set x [expr {$c*2}]; if {[catch {set x 55}] || $c} { puts "x=$x" } else { puts "x=$x else" } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
