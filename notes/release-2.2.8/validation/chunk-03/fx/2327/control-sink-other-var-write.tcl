proc p {c} { set x [expr {$c*2}]; if {$c} { set y 2; puts "x=$x y=$y" } else { puts none } }
foreach args {{0} {1}} {puts [list $args [catch {eval [linsert $args 0 p]} r] $r]}
