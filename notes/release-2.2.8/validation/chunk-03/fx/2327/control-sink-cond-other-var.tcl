proc p {c} { set x [expr {$c*2}]; set y 0; if {[incr y] > 0 && $c} { puts "x=$x y=$y" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
