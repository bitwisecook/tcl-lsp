proc p {c} { set x [expr {$c*2}]; if {$c == 5} { puts a } elseif {[incr x] > 100} { puts b } else { puts "x=$x" } }
foreach args {{0} {5}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
